use std::collections::HashMap;

use super::OrchestrationEditState;
use crate::ai::orchestration::config_state::{AuthSecretSelection, OrchestrationConfigState};

fn model_valid_among<'a>(valid: &'a [&'a str]) -> impl Fn(&str, &str, bool) -> bool + 'a {
    move |id, _harness, _is_local| valid.contains(&id)
}

#[test]
fn harness_change_saves_and_restores_per_harness_model_memory() {
    let state = OrchestrationConfigState::from_run_agents_fields(Some("sonnet"), Some("claude"));
    let mut edit_state = OrchestrationEditState {
        orchestration_config_state: state,
        saved_model_per_harness: HashMap::from([("opencode".to_string(), "gpt-5".to_string())]),
    };

    edit_state.apply_harness_change_core(
        "opencode",
        None,
        AuthSecretSelection::Unset,
        &model_valid_among(&["gpt-5", "sonnet", ""]),
        &|_| Some(String::new()),
    );

    // Restored the saved OpenCode model and remembered the claude model.
    assert_eq!(
        edit_state.orchestration_config_state.harness_type,
        "opencode"
    );
    assert_eq!(edit_state.orchestration_config_state.model_id, "gpt-5");
    assert_eq!(
        edit_state.saved_model_per_harness.get("claude"),
        Some(&"sonnet".to_string())
    );
}

#[test]
fn harness_change_applies_resolved_auth_selection() {
    let mut state = OrchestrationConfigState::from_run_agents_fields(Some("auto"), Some("oz"));
    state.auth_secret_selection = AuthSecretSelection::Named("old-key".to_string());
    let mut edit_state = OrchestrationEditState::new(state);

    edit_state.apply_harness_change_core(
        "claude",
        None,
        AuthSecretSelection::Named("anthropic-key".to_string()),
        &model_valid_among(&["auto"]),
        &|_| Some("auto".to_string()),
    );

    assert_eq!(
        edit_state.orchestration_config_state.auth_secret_selection,
        AuthSecretSelection::Named("anthropic-key".to_string())
    );
}

#[test]
fn revalidate_drops_deleted_named_secret_and_reseeds_from_resolved() {
    let mut state =
        OrchestrationConfigState::from_run_agents_fields(Some("sonnet"), Some("claude"));
    state.auth_secret_selection = AuthSecretSelection::Named("deleted-key".to_string());

    state.revalidate_after_catalog_change_core(
        Some(&["other-key".to_string()]),
        AuthSecretSelection::Named("other-key".to_string()),
        &model_valid_among(&["sonnet"]),
        &|_| Some("sonnet".to_string()),
    );

    assert_eq!(
        state.auth_secret_selection,
        AuthSecretSelection::Named("other-key".to_string())
    );
}

#[test]
fn revalidate_keeps_named_secret_still_present() {
    let mut state =
        OrchestrationConfigState::from_run_agents_fields(Some("sonnet"), Some("claude"));
    state.auth_secret_selection = AuthSecretSelection::Named("my-key".to_string());

    state.revalidate_after_catalog_change_core(
        Some(&["my-key".to_string()]),
        AuthSecretSelection::Unset,
        &model_valid_among(&["sonnet"]),
        &|_| Some("sonnet".to_string()),
    );

    assert_eq!(
        state.auth_secret_selection,
        AuthSecretSelection::Named("my-key".to_string())
    );
}

#[test]
fn revalidate_leaves_explicit_inherit_alone() {
    let mut state =
        OrchestrationConfigState::from_run_agents_fields(Some("sonnet"), Some("claude"));
    state.auth_secret_selection = AuthSecretSelection::Inherit;

    state.revalidate_after_catalog_change_core(
        Some(&[]),
        AuthSecretSelection::Named("persisted".to_string()),
        &model_valid_among(&["sonnet"]),
        &|_| Some("sonnet".to_string()),
    );

    assert_eq!(state.auth_secret_selection, AuthSecretSelection::Inherit);
}

#[test]
fn revalidate_resets_vanished_model_to_default() {
    let mut state = OrchestrationConfigState::from_run_agents_fields(Some("gone"), Some("claude"));

    state.revalidate_after_catalog_change_core(
        None,
        AuthSecretSelection::Unset,
        &model_valid_among(&[""]),
        &|_| Some(String::new()),
    );

    assert_eq!(state.model_id, "");
}
