//! Configuration pages and shared-model adapters for the orchestration card.

use warp::tui_export::{
    AIActionStatus, AIAgentActionId, BlocklistAIActionModel, OptionSnapshot,
    OrchestrationConfigState, OrchestrationEditState, RunAgentsRequest,
    accept_disabled_reason_with_auth, model_snapshot,
};
use warpui_core::{AppContext, ModelHandle};

/// Applies the TUI policy that the orchestration card only offers the Oz
/// harness, clearing any harness the streamed request brought with it.
pub(super) fn normalize_tui_local_harness(state: &mut OrchestrationConfigState) {
    if !state.harness_type.trim().is_empty() && !state.harness_type.eq_ignore_ascii_case("oz") {
        state.harness_type = "oz".to_string();
        state.model_id.clear();
    }
}

/// Builds a dispatched request from immutable card fields and edited run-wide state.
pub(super) fn build_request(
    fields: &RunAgentsRequest,
    state: &OrchestrationConfigState,
) -> RunAgentsRequest {
    RunAgentsRequest {
        summary: fields.summary.clone(),
        base_prompt: fields.base_prompt.clone(),
        skills: fields.skills.clone(),
        model_id: state.model_id.clone(),
        harness_type: state.harness_type.clone(),
        agent_run_configs: fields.agent_run_configs.clone(),
        plan_id: fields.plan_id.clone(),
        harness_auth_secret_name: state.auth_secret_name().map(str::to_string),
    }
}

/// One single-field configuration page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ConfigPage {
    Model,
}

impl ConfigPage {
    /// Returns the page question with the request's agent count pluralized.
    pub(super) fn question(self, agent_count: usize) -> String {
        let agent = if agent_count == 1 { "agent" } else { "agents" };
        match self {
            Self::Model => format!("Which model should the {agent} use?"),
        }
    }

    /// Whether this page opts into the selector's pinned search editor.
    pub(super) fn is_searchable(self) -> bool {
        true
    }
}

/// External orchestration behavior used by the block.
pub(super) trait OrchestrationBlockController {
    /// Returns the current lifecycle status for the action.
    fn action_status(
        &self,
        action_id: &AIAgentActionId,
        ctx: &AppContext,
    ) -> Option<AIActionStatus>;

    /// Builds the current option snapshot for a configuration page.
    fn snapshot_for_page(
        &self,
        page: ConfigPage,
        state: &OrchestrationConfigState,
        ctx: &AppContext,
    ) -> OptionSnapshot;

    /// Commits one page selection into the edit state.
    fn apply_page_selection(
        &self,
        page: ConfigPage,
        id: &str,
        edit_state: &mut OrchestrationEditState,
        fallback_base_model_id: Option<String>,
        ctx: &mut AppContext,
    );

    /// Returns the blocking reason when the edited configuration cannot launch.
    fn accept_disabled_reason(
        &self,
        state: &OrchestrationConfigState,
        ctx: &AppContext,
    ) -> Option<String>;

    /// Dispatches a request that has already passed validation.
    fn accept(&self, action_id: &AIAgentActionId, request: RunAgentsRequest, ctx: &mut AppContext);
}

/// Production controller backed by the shared orchestration models.
pub(super) struct ModelOrchestrationBlockController {
    pub(super) action_model: ModelHandle<BlocklistAIActionModel>,
}

impl OrchestrationBlockController for ModelOrchestrationBlockController {
    fn action_status(
        &self,
        action_id: &AIAgentActionId,
        ctx: &AppContext,
    ) -> Option<AIActionStatus> {
        self.action_model.as_ref(ctx).get_action_status(action_id)
    }

    fn snapshot_for_page(
        &self,
        page: ConfigPage,
        state: &OrchestrationConfigState,
        ctx: &AppContext,
    ) -> OptionSnapshot {
        match page {
            ConfigPage::Model => model_snapshot(state, ctx),
        }
    }

    fn apply_page_selection(
        &self,
        _page: ConfigPage,
        id: &str,
        edit_state: &mut OrchestrationEditState,
        _fallback_base_model_id: Option<String>,
        _ctx: &mut AppContext,
    ) {
        edit_state.orchestration_config_state.model_id = id.to_string();
    }

    fn accept_disabled_reason(
        &self,
        state: &OrchestrationConfigState,
        ctx: &AppContext,
    ) -> Option<String> {
        accept_disabled_reason_with_auth(state, ctx)
    }

    fn accept(&self, action_id: &AIAgentActionId, request: RunAgentsRequest, ctx: &mut AppContext) {
        self.action_model.update(ctx, |action_model, ctx| {
            action_model.execute_run_agents(action_id, request, ctx);
        });
    }
}
