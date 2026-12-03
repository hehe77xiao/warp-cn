use warpui::{App, AppContext, Entity};

use super::{accept_disabled_reason_with_auth, should_show_auth_secret_picker};
use crate::ai::orchestration::config_state::{AuthSecretSelection, OrchestrationConfigState};

/// Minimal entity used to borrow an `AppContext` inside `App::test`.
struct CtxProbe;

impl Entity for CtxProbe {
    type Event = ();
}

/// Runs `f` with a plain `AppContext` (no singletons registered).
fn with_app_ctx(f: impl FnOnce(&AppContext) + 'static) {
    App::test((), |mut app| async move {
        let probe = app.add_model(|_| CtxProbe);
        probe.update(&mut app, |_, ctx| f(ctx));
    });
}

fn state(harness: &str, auth: AuthSecretSelection) -> OrchestrationConfigState {
    let mut state = OrchestrationConfigState::from_run_agents_fields(Some("auto"), Some(harness));
    state.auth_secret_selection = auth;
    state
}

#[test]
fn accept_allowed_for_local_oz() {
    with_app_ctx(|ctx| {
        let state = state("oz", AuthSecretSelection::Unset);
        assert_eq!(accept_disabled_reason_with_auth(&state, ctx), None);
    });
}

#[test]
fn accept_blocked_for_product_disabled_local_codex() {
    with_app_ctx(|ctx| {
        let state = state("codex", AuthSecretSelection::Unset);
        assert_eq!(
            accept_disabled_reason_with_auth(&state, ctx),
            Some("Local Codex child agents are temporarily disabled.".to_string())
        );
    });
}

#[test]
fn auth_secret_picker_is_never_shown() {
    for harness in ["oz", "claude", "codex", "opencode"] {
        for auth in [
            AuthSecretSelection::Unset,
            AuthSecretSelection::Named("my-key".to_string()),
        ] {
            let state = state(harness, auth);
            assert!(
                !should_show_auth_secret_picker(&state),
                "the managed-secret picker must stay hidden for {harness}"
            );
        }
    }
}
