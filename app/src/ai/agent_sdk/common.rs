//! Common utilities for agent SDK commands.

use warpui::{AppContext, SingletonEntity};

use crate::ai::llms::{LLMId, LLMPreferences};

pub fn validate_agent_mode_base_model_id(
    model_id: &str,
    ctx: &AppContext,
) -> anyhow::Result<LLMId> {
    let llm_prefs = LLMPreferences::as_ref(ctx);
    let valid_ids = llm_prefs
        .get_base_llm_choices_for_agent_mode(ctx)
        .map(|info| info.id.clone())
        .collect::<Vec<_>>();
    let llm_id = classify_agent_mode_base_model_id(
        model_id,
        &valid_ids,
        llm_prefs.agent_mode_models_unavailable(),
    )?;
    // A user's own custom endpoint is only usable while the BYOE policy allows it; the
    // scope-shaped form of that check is gone, so the policy is consulted directly here.
    if llm_prefs.custom_llm_info_for_id(&llm_id).is_some()
        && !crate::plan::policy::are_member_byo_endpoints_allowed()
    {
        return Err(anyhow::anyhow!(
            "Model '{model_id}' is one of your own custom endpoints, which the current \
             policy does not allow."
        ));
    }
    Ok(llm_id)
}

/// Classifies a user-supplied agent-mode model id against the available model
/// list, distinguishing "the model list fetch failed (so the list is empty or
/// stale)" from "the id is genuinely not in a valid list".
fn classify_agent_mode_base_model_id(
    model_id: &str,
    valid_ids: &[LLMId],
    list_unavailable: bool,
) -> anyhow::Result<LLMId> {
    let llm_id: LLMId = model_id.into();
    if valid_ids.contains(&llm_id) {
        Ok(llm_id)
    } else if list_unavailable {
        Err(anyhow::anyhow!(
            "Could not retrieve the agent-mode model list from the server \
             (the request failed or returned no models). Try again later."
        ))
    } else {
        let suggestions = valid_ids
            .iter()
            .map(|id| id.to_string())
            .collect::<Vec<_>>()
            .join(", ");
        Err(anyhow::anyhow!(
            "Unknown model id '{model_id}'. Try one of: {suggestions}"
        ))
    }
}

#[cfg(test)]
#[path = "common_tests.rs"]
mod tests;
