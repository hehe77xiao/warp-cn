use warp_cli::agent::{
    Harness, HarnessTransport, RepositoryForge, RepositoryHeadRef, RepositoryPreparationOverride,
};
use warpui::App;

use super::{CommandAuthentication, command_authentication, resolve_cli_profile};
use crate::ai::agent_sdk::driver::AgentDriverOptions;
use crate::ai::agent_sdk::driver::environment::WorkspaceConfiguration;
use crate::ai::agent_types::{CodeForge, SourceRepo};
use crate::ai::execution_profiles::ExecutionProfileId;

#[test]
fn driver_validation_uses_live_repository_membership() {
    let source_repos = vec![
        SourceRepo::new(
            CodeForge::GitHub,
            "warpdotdev".to_string(),
            "warp".to_string(),
        ),
        SourceRepo::new(
            CodeForge::GitHub,
            "warpdotdev".to_string(),
            "added-after-dispatch".to_string(),
        ),
    ];
    let repository_preparation_overrides = vec![RepositoryPreparationOverride {
        code_forge: RepositoryForge::GitHub,
        repo_owner: "WarpDotDev".to_string(),
        repo_name: "Warp".to_string(),
        head: RepositoryHeadRef::CommitSha("0123456789abcdef0123456789abcdef01234567".to_string()),
        clone_from: Some(warp_cli::agent::RepositoryIdentity {
            code_forge: RepositoryForge::GitHub,
            repo_owner: "warpdotdev".to_string(),
            repo_name: "warp-for-benchmarks".to_string(),
        }),
        preserve_origin: true,
    }];

    let workspace = WorkspaceConfiguration::from_legacy(
        Vec::new(),
        source_repos,
        repository_preparation_overrides,
        false,
    )
    .unwrap();

    assert_eq!(
        workspace.source_repos,
        vec![
            SourceRepo::new(
                CodeForge::GitHub,
                "warpdotdev".to_string(),
                "warp".to_string(),
            ),
            SourceRepo::new(
                CodeForge::GitHub,
                "warpdotdev".to_string(),
                "added-after-dispatch".to_string(),
            ),
        ]
    );
}

pub(crate) fn agent_driver_options() -> AgentDriverOptions {
    AgentDriverOptions {
        working_dir: std::env::current_dir().unwrap(),
        task_id: None,
        use_factory_repositories: false,
        experimental: None,
        parent_run_id: None,
        idle_on_complete: None,
        idle_on_fail: None,
        resume: None,
        workspace: WorkspaceConfiguration::default(),
        computer_use_config: None,
        selected_harness: Harness::Oz,
        harness_transport: HarnessTransport::Pty,
        third_party_harness_model_config: None,
        skip_initial_turn: false,
        strict_mcp_startup: false,
        mcp_startup_timeout: None,
    }
}

#[test]
fn pending_api_key_is_selected_for_command_authentication() {
    assert_eq!(
        command_authentication(Some("api-key".to_owned())),
        Some(CommandAuthentication::PendingApiKey("api-key".to_owned()))
    );
}

#[test]
fn no_pending_api_key_has_no_authentication_source() {
    assert_eq!(command_authentication(None), None);
}

#[test]
fn unknown_profile_id_fails_with_the_id() {
    App::test((), |mut app| async move {
        init_profiles_for_cli_test(&mut app);
        let err = app
            .read(|ctx| resolve_cli_profile(Some("missing"), ctx))
            .unwrap_err();
        assert!(err.to_string().contains("missing"));
    })
}

#[test]
fn invalid_profile_key_fails() {
    App::test((), |mut app| async move {
        init_profiles_for_cli_test(&mut app);
        let err = app
            .read(|ctx| resolve_cli_profile(Some("bad key!"), ctx))
            .unwrap_err();
        assert!(err.to_string().contains("bad key!"));
    })
}

#[test]
fn known_profile_resolves() {
    App::test((), |mut app| async move {
        init_profiles_for_cli_test(&mut app);
        let resolved = app
            .read(|ctx| resolve_cli_profile(Some("default"), ctx))
            .unwrap();
        assert_eq!(resolved, Some(ExecutionProfileId::default_profile()));
        assert_eq!(
            app.read(|ctx| resolve_cli_profile(None, ctx)).unwrap(),
            None
        );
    })
}

fn init_profiles_for_cli_test(app: &mut App) {
    use crate::ai::execution_profiles::AIExecutionProfilesModel;
    use crate::test_util::settings::initialize_settings_for_tests;
    use crate::workspaces::user_workspaces::UserWorkspaces;

    initialize_settings_for_tests(app);
    app.add_singleton_model(UserWorkspaces::default_mock);
    app.add_singleton_model(crate::ai::llms::LLMPreferences::new);
    app.add_singleton_model(AIExecutionProfilesModel::new);
}
