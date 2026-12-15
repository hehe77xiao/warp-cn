use ai::LLMProvider;
use warpui::App;

use super::*;
use crate::settings::AISettings;

fn initialize_app(app: &mut App) {
    app.add_singleton_model(|_| NetworkStatus::new());
    app.update(crate::settings::init_and_register_user_preferences);
    app.add_singleton_model(AISettings::new_with_defaults);
    app.update(|ctx| {
        warpui_extras::secure_storage::register_noop("test", ctx);
        ctx.add_singleton_model(ApiKeyManager::new);
    });
}

fn determine_state(app: &mut App) -> PromptAlertState {
    app.read(|ctx| PromptAlertView::determine_state(ctx))
}

#[test]
fn test_no_credentials_online_maps_to_request_limit_reached() {
    App::test((), |mut app| async move {
        initialize_app(&mut app);
        assert_eq!(
            determine_state(&mut app),
            PromptAlertState::RequestLimitReached
        );
    });
}

#[test]
fn test_provider_key_maps_to_no_alert() {
    App::test((), |mut app| async move {
        initialize_app(&mut app);

        ApiKeyManager::handle(&app).update(&mut app, |manager, ctx| {
            manager.set_provider_key(LLMProvider::OpenAI, Some("test-key".to_string()), ctx);
        });

        assert_eq!(determine_state(&mut app), PromptAlertState::NoAlert);
    });
}

#[test]
fn test_offline_maps_to_no_connection() {
    App::test((), |mut app| async move {
        initialize_app(&mut app);

        NetworkStatus::handle(&app).update(&mut app, |status, ctx| {
            status.reachability_changed(false, ctx);
        });

        assert_eq!(determine_state(&mut app), PromptAlertState::NoConnection);
    });
}

#[test]
fn test_state_texts() {
    assert_eq!(
        PromptAlertState::NoConnection.primary_text(),
        "No internet connection"
    );
    assert_eq!(
        PromptAlertState::RequestLimitReached.primary_text(),
        "Out of credits"
    );
    assert_eq!(PromptAlertState::NoAlert.primary_text(), "");

    assert_eq!(
        PromptAlertState::RequestLimitReached.tooltip_text(),
        Some("Out of credits")
    );
    assert_eq!(PromptAlertState::NoConnection.tooltip_text(), None);
    assert_eq!(PromptAlertState::NoAlert.tooltip_text(), None);
}

#[test]
fn test_alert_blocking_matches_state() {
    assert!(does_alert_block_ai_requests(
        &PromptAlertState::NoConnection
    ));
    assert!(does_alert_block_ai_requests(
        &PromptAlertState::RequestLimitReached
    ));
    assert!(!does_alert_block_ai_requests(&PromptAlertState::NoAlert));
}
