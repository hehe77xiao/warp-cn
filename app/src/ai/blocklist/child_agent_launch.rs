//! Frontend-neutral preparation and settings propagation for local Oz children.

use warpui::{AppContext, EntityId, SingletonEntity as _};
#[cfg(not(target_family = "wasm"))]
use {
    crate::ai::agent::conversation::AIConversationId,
    crate::ai::ambient_agents::AmbientAgentTaskId,
    crate::ai::ambient_agents::task::normalize_orchestrator_agent_name,
    crate::ai::blocklist::{BlocklistAIHistoryModel, StartAgentRequestId},
};

#[cfg(not(target_family = "wasm"))]
use crate::ai::llms::LLMId;
use crate::ai::llms::LLMPreferences;

/// Server-side state prepared before a frontend creates the child's surface.
#[cfg(not(target_family = "wasm"))]
pub struct PreparedLocalOzChildLaunch {
    pub task_id: AmbientAgentTaskId,
    pub conversation_name: String,
}

/// Prepares the local launch state for a GUI hidden-pane or TUI
/// background-session launch.
#[cfg(not(target_family = "wasm"))]
pub fn prepare_local_oz_child_launch(name: &str) -> PreparedLocalOzChildLaunch {
    let agent_name = normalize_orchestrator_agent_name(name);
    PreparedLocalOzChildLaunch {
        task_id: AmbientAgentTaskId::new_local(),
        conversation_name: agent_name.unwrap_or_default(),
    }
}

/// Indexes a freshly created local Oz child conversation's run id in
/// `BlocklistAIHistoryModel` and completes its pending `StartAgentRequest`.
///
/// The run-id index is also the SSE remote-child placeholder's idempotency
/// key, so a launch that skipped this call would be indistinguishable from
/// one that never happened, letting a racing `child_agent_started` event
/// create a duplicate conversation for the same run.
#[cfg(not(target_family = "wasm"))]
pub fn finish_local_oz_child_conversation(
    conversation_id: AIConversationId,
    terminal_surface_id: EntityId,
    task_id: AmbientAgentTaskId,
    request_id: StartAgentRequestId,
    ctx: &mut AppContext,
) {
    BlocklistAIHistoryModel::handle(ctx).update(ctx, |model, ctx| {
        model.assign_run_id_for_conversation(
            conversation_id,
            task_id.to_string(),
            Some(task_id),
            terminal_surface_id,
            ctx,
        );
        model.record_new_conversation_request_complete(request_id, conversation_id, ctx);
    });
}

/// Copies the parent's effective base model to a child surface before its
/// first request is sent.
pub fn inherit_child_agent_settings(
    parent_surface_id: EntityId,
    child_surface_id: EntityId,
    ctx: &mut AppContext,
) {
    let parent_base_model_id = LLMPreferences::as_ref(ctx)
        .get_active_base_model(ctx, Some(parent_surface_id))
        .id
        .clone();
    LLMPreferences::handle(ctx).update(ctx, |preferences, ctx| {
        preferences.update_preferred_agent_mode_llm(&parent_base_model_id, child_surface_id, ctx);
    });
}

/// Applies a non-empty run-wide model override after parent settings have
/// been inherited.
#[cfg(not(target_family = "wasm"))]
pub fn apply_child_agent_model_override(
    child_surface_id: EntityId,
    model_id: Option<&str>,
    ctx: &mut AppContext,
) {
    let Some(model_id) = model_id.map(str::trim).filter(|id| !id.is_empty()) else {
        return;
    };
    let model_id = LLMId::from(model_id);
    LLMPreferences::handle(ctx).update(ctx, |preferences, ctx| {
        preferences.set_agent_mode_llm_override(child_surface_id, model_id, ctx);
    });
}
