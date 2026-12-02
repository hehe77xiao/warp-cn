use warpui::{App, SingletonEntity as _};

use super::*;
use crate::test_util::settings::initialize_settings_for_tests;

#[test]
fn auth_secret_preferences_are_keyed_by_harness() {
    App::test((), |mut app| async move {
        initialize_settings_for_tests(&mut app);

        CloudAgentSettings::handle(&app).update(&mut app, |settings, ctx| {
            settings.persist_auth_secret_preference(
                Harness::Claude,
                Some(AuthSecretPreference::Named("claude".to_string())),
                ctx,
            );
            settings.persist_auth_secret_preference(
                Harness::Codex,
                Some(AuthSecretPreference::Inherit),
                ctx,
            );
            settings.persist_auth_secret_preference(
                Harness::Claude,
                Some(AuthSecretPreference::Inherit),
                ctx,
            );
        });

        app.read(|ctx| {
            let settings = CloudAgentSettings::as_ref(ctx);
            assert_eq!(
                settings.auth_secret_preference(Harness::Claude),
                Some(AuthSecretPreference::Inherit)
            );
            assert_eq!(
                settings.auth_secret_preference(Harness::Codex),
                Some(AuthSecretPreference::Inherit)
            );
            assert_eq!(settings.auth_secret_preference(Harness::Gemini), None);
        });
    });
}

#[test]
fn scoped_preferences_override_legacy_fallback() {
    App::test((), |mut app| async move {
        initialize_settings_for_tests(&mut app);

        CloudAgentSettings::handle(&app).update(&mut app, |settings, ctx| {
            settings
                .last_selected_auth_secret
                .set_value(
                    HashMap::from([(
                        Harness::Claude.config_name().to_string(),
                        "legacy".to_string(),
                    )]),
                    ctx,
                )
                .unwrap();
        });
        app.read(|ctx| {
            assert_eq!(
                CloudAgentSettings::as_ref(ctx).auth_secret_preference(Harness::Claude),
                Some(AuthSecretPreference::Named("legacy".to_string()))
            );
        });

        CloudAgentSettings::handle(&app).update(&mut app, |settings, ctx| {
            settings.persist_auth_secret_preference(
                Harness::Claude,
                Some(AuthSecretPreference::Inherit),
                ctx,
            );
        });
        app.read(|ctx| {
            let settings = CloudAgentSettings::as_ref(ctx);
            assert_eq!(
                settings.auth_secret_preference(Harness::Claude),
                Some(AuthSecretPreference::Inherit)
            );
            assert_eq!(
                settings
                    .last_selected_auth_secret
                    .value()
                    .get(Harness::Claude.config_name())
                    .map(String::as_str),
                Some("legacy")
            );
        });
    });
}
