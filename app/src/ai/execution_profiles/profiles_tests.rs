use settings_value::SettingsValue as _;
use warp_core::settings::Setting as _;
use warpui::{App, EntityId, ModelHandle, SingletonEntity};

use super::{
    AIExecutionProfilesModel, ActionPermission, ExecutionProfileId, ExecutionProfilesConfig,
};
use crate::ai::llms::LLMPreferences;
use crate::settings::{AISettings, AgentModeCommandExecutionPredicate};
use crate::test_util::settings::initialize_settings_for_tests;
use crate::workspaces::user_workspaces::UserWorkspaces;

struct ProfilesTestState {
    profiles: ModelHandle<AIExecutionProfilesModel>,
}

fn read_collection(app: &App) -> ExecutionProfilesConfig {
    app.read(|ctx| AISettings::as_ref(ctx).execution_profiles.value().clone())
}

fn initialize_profiles_test(app: &mut App) -> ProfilesTestState {
    initialize_settings_for_tests(app);
    app.add_singleton_model(UserWorkspaces::default_mock);
    app.add_singleton_model(LLMPreferences::new);
    let profiles = app.add_singleton_model(AIExecutionProfilesModel::new);
    ProfilesTestState { profiles }
}

#[test]
fn migration_synthesizes_default_from_scalar_settings() {
    App::test((), |mut app| async move {
        initialize_settings_for_tests(&mut app);
        app.add_singleton_model(UserWorkspaces::default_mock);
        app.add_singleton_model(LLMPreferences::new);

        // Configure legacy scalar settings before the model migrates.
        AISettings::handle(&mut app).update(&mut app, |settings, ctx| {
            settings
                .agent_mode_command_execution_allowlist
                .set_value(
                    vec![AgentModeCommandExecutionPredicate::new_regex("cargo test").unwrap()],
                    ctx,
                )
                .unwrap();
            settings
                .agent_mode_command_execution_denylist
                .set_value(vec![], ctx)
                .unwrap();
            settings
                .agent_mode_coding_file_read_allowlist
                .set_value(vec![], ctx)
                .unwrap();
        });

        let profiles = app.add_singleton_model(AIExecutionProfilesModel::new);

        let config = read_collection(&app);
        let default = config
            .profile(&ExecutionProfileId::default_profile())
            .unwrap();
        assert_eq!(default.name, "Default");
        assert!(default.is_default_profile);
        assert_eq!(
            default.command_allowlist,
            vec![AgentModeCommandExecutionPredicate::new_regex("cargo test").unwrap()]
        );
        assert_eq!(config.profiles().count(), 1);

        // Migration wrote explicitly, so the setting is no longer unset.
        let explicitly_set = app.read(|ctx| {
            AISettings::as_ref(ctx)
                .execution_profiles
                .is_value_explicitly_set()
        });
        assert!(explicitly_set);
        let _ = profiles;
    })
}

#[test]
fn migration_does_not_overwrite_existing_collection() {
    App::test((), |mut app| async move {
        let ProfilesTestState { profiles } = initialize_profiles_test(&mut app);

        // Create a custom profile so the collection exists and is explicit.
        let custom_id = profiles
            .update(&mut app, |model, ctx| model.create_profile(ctx))
            .unwrap();

        // A second migration attempt must not touch the collection.
        profiles.update(&mut app, |model, ctx| {
            model.migrate_legacy_scalar_settings(ctx);
        });

        let config = read_collection(&app);
        assert!(config.profile(&custom_id).is_some());
        assert_eq!(config.profiles().count(), 2);
    })
}

#[test]
fn create_profile_clones_default_and_delete_rejects_default() {
    App::test((), |mut app| async move {
        let ProfilesTestState { profiles } = initialize_profiles_test(&mut app);

        let custom_id = profiles
            .update(&mut app, |model, ctx| model.create_profile(ctx))
            .unwrap();
        let config = read_collection(&app);
        let custom = config.profile(&custom_id).unwrap();
        let default = config
            .profile(&ExecutionProfileId::default_profile())
            .unwrap();
        assert_eq!(custom.name, default.name);
        assert!(!custom.is_default_profile);

        // Deleting the default is rejected.
        profiles.update(&mut app, |model, ctx| {
            model.delete_profile(&ExecutionProfileId::default_profile(), ctx);
        });
        let config = read_collection(&app);
        assert!(
            config
                .profile(&ExecutionProfileId::default_profile())
                .is_some()
        );

        // Deleting a custom profile removes it.
        profiles.update(&mut app, |model, ctx| {
            model.delete_profile(&custom_id, ctx);
        });
        let config = read_collection(&app);
        assert!(config.profile(&custom_id).is_none());
    })
}

#[test]
fn deleted_session_profile_falls_back_to_default() {
    App::test((), |mut app| async move {
        let ProfilesTestState { profiles } = initialize_profiles_test(&mut app);

        let custom_id = profiles
            .update(&mut app, |model, ctx| model.create_profile(ctx))
            .unwrap();
        let terminal_view_id = EntityId::new();
        profiles.update(&mut app, |model, ctx| {
            assert!(model.set_session_profile_override(terminal_view_id, &custom_id, ctx));
        });

        // While the profile exists, the session resolves to it.
        profiles.read(&app, |model, ctx| {
            let config = AISettings::as_ref(ctx).execution_profiles.value();
            assert_eq!(
                model.active_profile_id(config, Some(terminal_view_id)),
                custom_id
            );
        });

        profiles.update(&mut app, |model, ctx| {
            model.delete_profile(&custom_id, ctx);
        });

        // After deletion the session falls back to default.
        profiles.read(&app, |model, ctx| {
            let config = AISettings::as_ref(ctx).execution_profiles.value();
            assert_eq!(
                model.active_profile_id(config, Some(terminal_view_id)),
                ExecutionProfileId::default_profile()
            );
        });
    })
}

#[test]
fn unknown_session_override_is_rejected() {
    App::test((), |mut app| async move {
        let ProfilesTestState { profiles } = initialize_profiles_test(&mut app);
        let terminal_view_id = EntityId::new();
        profiles.update(&mut app, |model, ctx| {
            let missing = ExecutionProfileId::parse("missing").unwrap();
            assert!(!model.set_session_profile_override(terminal_view_id, &missing, ctx));
        });
    })
}

#[test]
fn collection_round_trips_through_settings() {
    App::test((), |mut app| async move {
        let ProfilesTestState { profiles } = initialize_profiles_test(&mut app);

        profiles.update(&mut app, |model, ctx| {
            model.set_execute_commands(
                &ExecutionProfileId::default_profile(),
                ActionPermission::AlwaysAllow,
                ctx,
            );
        });

        let config = read_collection(&app);
        let default = config
            .profile(&ExecutionProfileId::default_profile())
            .unwrap();
        assert_eq!(default.execute_commands, ActionPermission::AlwaysAllow);

        // File representation round-trips back to the same collection.
        let value = config.to_file_value();
        let restored = ExecutionProfilesConfig::from_file_value(&value).unwrap();
        assert_eq!(restored, config);
    })
}
