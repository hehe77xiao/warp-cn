use std::cell::{Cell, RefCell};
use std::rc::Rc;

use ai::agent::orchestration_config::{OrchestrationConfig, OrchestrationConfigStatus};
use warp::tui_export::{
    AIActionStatus, AIAgentAction, AIAgentActionId, AIAgentActionType, AIConversationId,
    Appearance, AuthSecretSelection, OptionRow, OptionSnapshot, OptionSourceStatus,
    OrchestrationConfigState, OrchestrationEditState, RunAgentsAgentRunConfig, RunAgentsRequest,
    ServerApiProvider, TaskId, UserWorkspaces, register_tui_session_view_test_singletons,
};
use warp_core::features::FeatureFlag;
use warpui::platform::WindowStyle;
use warpui::{AddWindowOptions, App, SingletonEntity as _, ViewHandle};
use warpui_core::elements::tui::{TuiBufferExt, TuiRect};
use warpui_core::keymap::Keystroke;
use warpui_core::presenter::tui::TuiPresenter;
use warpui_core::{TuiView as _, TypedActionView as _, WindowInvalidation};

use super::{
    CardMode, ConfigPage, OrchestrationBlockController, TuiOrchestrationBlock,
    TuiOrchestrationBlockAction, TuiOrchestrationBlockEvent, build_request,
};
use crate::option_selector::{TuiOptionSelectorAction, TuiOptionSelectorEvent};
use crate::test_fixtures::TestHostView;

/// Builds a request with the given harness.
fn request(harness: &str) -> RunAgentsRequest {
    RunAgentsRequest {
        summary: "Parallelize the task.".to_string(),
        base_prompt: "base".to_string(),
        skills: Vec::new(),
        model_id: "auto".to_string(),
        harness_type: harness.to_string(),
        agent_run_configs: vec![RunAgentsAgentRunConfig {
            name: "researcher".to_string(),
            prompt: "research".to_string(),
            title: "Researcher".to_string(),
            agent_identity_uid: String::new(),
            model_id: String::new(),
        }],
        plan_id: "plan-1".to_string(),
        harness_auth_secret_name: None,
    }
}

#[test]
fn edit_state_carries_the_request_auth_secret() {
    let mut with_secret = request("claude");
    with_secret.harness_auth_secret_name = Some("work-key".to_string());
    let state = TuiOrchestrationBlock::config_state_from_request(&with_secret, None);
    assert_eq!(
        state.auth_secret_selection,
        AuthSecretSelection::Named("work-key".to_string()),
    );
    // Absence means "no choice yet", not Inherit.
    let state = TuiOrchestrationBlock::config_state_from_request(&request("claude"), None);
    assert_eq!(state.auth_secret_selection, AuthSecretSelection::Unset);
}

#[test]
fn the_model_page_is_searchable() {
    assert!(ConfigPage::Model.is_searchable());
}

#[test]
fn page_sequence_is_model_only() {
    let state = TuiOrchestrationBlock::config_state_from_request(&request("oz"), None);
    assert_eq!(
        TuiOrchestrationBlock::page_sequence(&state),
        vec![ConfigPage::Model],
    );
}

#[test]
fn edit_state_is_overridden_by_an_approved_config() {
    let incoming = request("oz");
    let config = OrchestrationConfig {
        model_id: "sonnet".to_string(),
        harness_type: "claude".to_string(),
    };
    let state = TuiOrchestrationBlock::config_state_from_request(
        &incoming,
        Some(&(config.clone(), OrchestrationConfigStatus::Approved)),
    );
    assert_eq!(state.harness_type, "claude");
    assert_eq!(state.model_id, "sonnet");

    // A disapproved config does not override the request.
    let state = TuiOrchestrationBlock::config_state_from_request(
        &incoming,
        Some(&(config, OrchestrationConfigStatus::Disapproved)),
    );
    assert_eq!(state.harness_type, "oz");
    assert_eq!(state.model_id, "auto");
}

#[test]
fn unapproved_local_request_forces_oz_harness() {
    let state = TuiOrchestrationBlock::config_state_from_request(&request("claude"), None);

    assert_eq!(state.harness_type, "oz");
    assert_eq!(state.model_id, "");
}
#[test]
fn local_request_with_implicit_oz_harness_preserves_explicit_model() {
    let mut incoming = request("");
    incoming.model_id = "claude-3-5-haiku".to_string();

    let state = TuiOrchestrationBlock::config_state_from_request(&incoming, None);

    assert_eq!(state.harness_type, "");
    assert_eq!(state.model_id, "claude-3-5-haiku");
}

#[test]
fn build_request_carries_card_fields_and_edited_run_wide_state() {
    let original = request("oz");
    let mut state = TuiOrchestrationBlock::config_state_from_request(&original, None);
    state.model_id = "gpt-5".to_string();
    state.harness_type = "codex".to_string();
    state.auth_secret_selection = AuthSecretSelection::Named("codex-key".to_string());

    let built = build_request(&original, &state);
    // Card fields pass through unchanged.
    assert_eq!(built.summary, original.summary);
    assert_eq!(built.base_prompt, original.base_prompt);
    assert_eq!(built.agent_run_configs, original.agent_run_configs);
    assert_eq!(built.plan_id, original.plan_id);
    // Run-wide fields come from the edited state.
    assert_eq!(built.model_id, "gpt-5");
    assert_eq!(built.harness_type, "codex");
    // Managed auth secrets only ride on cloud dispatches; a stale
    // `Named(_)` selection must not leak into the local request.
    assert_eq!(built.harness_auth_secret_name, None);
}

#[derive(Default)]
struct TestController {
    executed_requests: RefCell<Vec<RunAgentsRequest>>,
    accept_error: RefCell<Option<String>>,
}

impl OrchestrationBlockController for TestController {
    fn action_status(
        &self,
        _action_id: &AIAgentActionId,
        _ctx: &warpui::AppContext,
    ) -> Option<AIActionStatus> {
        Some(AIActionStatus::Blocked)
    }

    fn snapshot_for_page(
        &self,
        page: ConfigPage,
        _state: &OrchestrationConfigState,
        _ctx: &warpui::AppContext,
    ) -> OptionSnapshot {
        let (rows, selected_id) = match page {
            ConfigPage::Model => (vec![row("auto", "Auto")], "auto"),
        };
        OptionSnapshot {
            rows,
            selected_id: Some(selected_id.to_string()),
            status: OptionSourceStatus::Ready,
            footer: None,
        }
    }

    fn apply_page_selection(
        &self,
        page: ConfigPage,
        id: &str,
        edit_state: &mut OrchestrationEditState,
        _fallback_base_model_id: Option<String>,
        _ctx: &mut warpui::AppContext,
    ) {
        let state = &mut edit_state.orchestration_config_state;
        match page {
            ConfigPage::Model => state.model_id = id.to_string(),
        }
    }

    fn accept_disabled_reason(
        &self,
        _state: &OrchestrationConfigState,
        _ctx: &warpui::AppContext,
    ) -> Option<String> {
        self.accept_error.borrow().clone()
    }

    fn accept(
        &self,
        _action_id: &AIAgentActionId,
        request: RunAgentsRequest,
        _ctx: &mut warpui::AppContext,
    ) {
        self.executed_requests.borrow_mut().push(request);
    }
}

/// Builds an enabled test option row.
fn row(id: &str, label: &str) -> OptionRow {
    OptionRow {
        id: id.to_string(),
        label: label.to_string(),
        harness: None,
        badge: None,
        disabled_reason: None,
    }
}

/// Constructs an interactive block with the local fake controller.
fn test_block(
    app: &mut App,
    request: &RunAgentsRequest,
) -> (ViewHandle<TuiOrchestrationBlock>, Rc<TestController>) {
    app.add_singleton_model(|_| Appearance::mock());
    app.update(warp_core::telemetry::testing::MockTelemetryContextProvider::register);
    app.add_singleton_model(|_| ServerApiProvider::new_for_test());
    app.add_singleton_model(|ctx| {
        let provider = ServerApiProvider::as_ref(ctx);
        UserWorkspaces::mock(provider.get_workspace_client(), Vec::new(), ctx)
    });
    let action = AIAgentAction {
        id: AIAgentActionId::from("run-agents-1".to_string()),
        task_id: TaskId::new("task-1".to_string()),
        action: AIAgentActionType::RunAgents(request.clone()),
        requires_result: true,
    };
    let controller = Rc::new(TestController::default());
    let controller_for_view: Rc<dyn OrchestrationBlockController> = controller.clone();
    let request = request.clone();
    let view = app.update(|ctx| {
        let (window_id, _) = ctx.add_tui_window(
            AddWindowOptions {
                window_style: WindowStyle::NotStealFocus,
                ..Default::default()
            },
            |_| TestHostView,
        );
        ctx.add_typed_action_tui_view(window_id, move |ctx| {
            TuiOrchestrationBlock::from_parts(
                AIConversationId::new(),
                action,
                &request,
                None,
                controller_for_view,
                Some("auto".to_string()),
                false,
                Vec::new(),
                ctx,
            )
        })
    });
    (view, controller)
}

/// Dispatches a typed action directly to the test block.
fn act(
    app: &mut App,
    block: &ViewHandle<TuiOrchestrationBlock>,
    action: TuiOrchestrationBlockAction,
) {
    block.update(app, |block, ctx| block.handle_action(&action, ctx));
}

/// Builds an interactive block backed by the full session-view singleton set,
/// so the acceptance card body (harness/model labels) can actually render.
fn renderable_test_block(app: &mut App) -> ViewHandle<TuiOrchestrationBlock> {
    register_tui_session_view_test_singletons(app);
    let request = request("oz");
    let action = AIAgentAction {
        id: AIAgentActionId::from("run-agents-1".to_string()),
        task_id: TaskId::new("task-1".to_string()),
        action: AIAgentActionType::RunAgents(request.clone()),
        requires_result: true,
    };
    let controller: Rc<dyn OrchestrationBlockController> = Rc::new(TestController::default());
    app.update(|ctx| {
        let (window_id, _) = ctx.add_tui_window(
            AddWindowOptions {
                window_style: WindowStyle::NotStealFocus,
                ..Default::default()
            },
            |_| TestHostView,
        );
        ctx.add_typed_action_tui_view(window_id, move |ctx| {
            TuiOrchestrationBlock::from_parts(
                AIConversationId::new(),
                action,
                &request,
                None,
                controller,
                Some("auto".to_string()),
                false,
                Vec::new(),
                ctx,
            )
        })
    })
}

fn rendered_block_lines(block: &ViewHandle<TuiOrchestrationBlock>, app: &App) -> Vec<String> {
    app.read(|ctx| {
        TuiPresenter::new()
            .present_element(
                block.as_ref(ctx).render(ctx),
                TuiRect::new(0, 0, 80, 12),
                ctx,
            )
            .buffer
            .to_lines()
    })
}

#[test]
fn acceptance_card_discloses_nested_children_only_with_multi_level_enabled() {
    let disclosure = "These agents may start their own child agents.";
    {
        let _flag = FeatureFlag::MultiLevelOrchestration.override_enabled(true);
        App::test((), |mut app| async move {
            let block = renderable_test_block(&mut app);
            let lines = rendered_block_lines(&block, &app);
            assert!(
                lines.iter().any(|line| line.contains(disclosure)),
                "acceptance card must carry the multi-level disclosure: {lines:?}"
            );
        });
    }
    {
        let _flag = FeatureFlag::MultiLevelOrchestration.override_enabled(false);
        App::test((), |mut app| async move {
            let block = renderable_test_block(&mut app);
            let lines = rendered_block_lines(&block, &app);
            assert!(
                !lines.iter().any(|line| line.contains("child agents")),
                "the disclosure is gated on the multi-level flag: {lines:?}"
            );
        });
    }
}

#[test]
fn selector_layout_invalidations_are_forwarded() {
    App::test((), |mut app| async move {
        let (block, _) = test_block(&mut app, &request("oz"));
        let events = Rc::new(RefCell::new(Vec::new()));
        let captured_events = events.clone();
        app.update(|ctx| {
            ctx.subscribe_to_view(&block, move |_, event, _| {
                captured_events.borrow_mut().push(event.clone());
            });
        });

        block.update(&mut app, |block, ctx| {
            block.handle_selector_event(&TuiOptionSelectorEvent::LayoutInvalidated, ctx);
        });

        assert!(
            events
                .borrow()
                .iter()
                .any(|event| matches!(event, TuiOrchestrationBlockEvent::LayoutInvalidated))
        );
    });
}

#[test]
fn configure_enters_the_only_page_and_commit_returns_to_acceptance() {
    App::test((), |mut app| async move {
        let (block, _) = test_block(&mut app, &request("oz"));
        act(&mut app, &block, TuiOrchestrationBlockAction::Configure);
        assert_eq!(
            block.read(&app, |block, _| block.mode),
            CardMode::Configuring {
                page: ConfigPage::Model
            }
        );

        let selector = app.read(|ctx| block.as_ref(ctx).selector.clone());
        selector.update(&mut app, |selector, ctx| {
            selector.handle_action(&TuiOptionSelectorAction::ConfirmSelected, ctx);
        });
        assert_eq!(
            block.read(&app, |block, _| block.mode),
            CardMode::Acceptance
        );
    });
}
#[test]
fn focusing_a_configuring_card_delegates_to_the_selector() {
    App::test((), |mut app| async move {
        let (block, _) = test_block(&mut app, &request("oz"));
        act(&mut app, &block, TuiOrchestrationBlockAction::Configure);
        let selector = app.read(|ctx| block.as_ref(ctx).selector.clone());
        assert!(app.read(|ctx| selector.is_focused(ctx)));

        block.update(&mut app, |_, ctx| ctx.focus_self());

        assert!(app.read(|ctx| selector.is_focused(ctx)));
    });
}

#[test]
fn opening_configuration_only_invalidates_layout() {
    App::test((), |mut app| async move {
        let (block, _) = test_block(&mut app, &request("oz"));
        let events = Rc::new(RefCell::new(Vec::new()));
        let captured_events = events.clone();
        app.update(|ctx| {
            ctx.subscribe_to_view(&block, move |_, event, _| {
                captured_events.borrow_mut().push(event.clone());
            });
        });

        act(&mut app, &block, TuiOrchestrationBlockAction::Configure);

        assert!(
            events
                .borrow()
                .iter()
                .any(|event| matches!(event, TuiOrchestrationBlockEvent::LayoutInvalidated))
        );
        assert!(
            !events
                .borrow()
                .iter()
                .any(|event| matches!(event, TuiOrchestrationBlockEvent::BlockingStateChanged))
        );
    });
}

#[test]
fn model_selector_arrows_navigate_after_search_takes_focus() {
    App::test((), |mut app| async move {
        app.update(crate::option_selector::init);
        let (block, _) = test_block(&mut app, &request("oz"));
        block.update(&mut app, |block, ctx| {
            block.open_page(ConfigPage::Model, ctx);
        });
        let selector = app.read(|ctx| block.as_ref(ctx).selector.clone());
        let mut presenter = TuiPresenter::new();
        app.update(|ctx| {
            let mut invalidation = WindowInvalidation::default();
            invalidation.updated.insert(block.id());
            invalidation.updated.insert(selector.id());
            invalidation
                .updated
                .extend(selector.as_ref(ctx).child_view_ids(ctx));
            presenter.invalidate(&invalidation, ctx, block.window_id(ctx));
            presenter.present(ctx, &block, TuiRect::new(0, 0, 80, 20));
        });

        let window_id = app.read(|ctx| block.window_id(ctx));
        let up_handled = app
            .dispatch_keystroke(
                window_id,
                &[block.id(), selector.id()],
                &Keystroke::parse("up").expect("valid keystroke"),
                false,
            )
            .expect("keystroke dispatch succeeds");
        assert!(up_handled);
        let search_field = app.read(|ctx| {
            selector
                .as_ref(ctx)
                .search_field_for_test()
                .expect("model page has a search field")
        });
        assert!(app.read(|ctx| search_field.as_ref(ctx).is_focused()));

        let down_handled = app
            .dispatch_keystroke(
                window_id,
                &[block.id(), selector.id(), search_field.id()],
                &Keystroke::parse("down").expect("valid keystroke"),
                false,
            )
            .expect("keystroke dispatch succeeds");
        assert!(down_handled);
        app.read(|ctx| {
            assert!(selector.is_focused(ctx));
            assert_eq!(selector.as_ref(ctx).highlighted_index(), Some(0));
        });
    });
}

#[test]
fn blocked_accept_invalidates_card_layout() {
    App::test((), |mut app| async move {
        let (block, controller) = test_block(&mut app, &request("oz"));
        *controller.accept_error.borrow_mut() = Some("Choose a model.".to_string());
        let layout_invalidations = Rc::new(Cell::new(0));
        let blocking_state_changes = Rc::new(Cell::new(0));
        let layout_invalidations_for_subscription = layout_invalidations.clone();
        let blocking_state_changes_for_subscription = blocking_state_changes.clone();
        app.update(|ctx| {
            ctx.subscribe_to_view(&block, move |_, event, _| match event {
                TuiOrchestrationBlockEvent::BlockingStateChanged => {
                    blocking_state_changes_for_subscription
                        .set(blocking_state_changes_for_subscription.get() + 1);
                }
                TuiOrchestrationBlockEvent::RejectRequested => {}
                TuiOrchestrationBlockEvent::LayoutInvalidated => {
                    layout_invalidations_for_subscription
                        .set(layout_invalidations_for_subscription.get() + 1);
                }
            });
        });

        act(&mut app, &block, TuiOrchestrationBlockAction::Accept);
        assert_eq!(layout_invalidations.get(), 1);
        assert_eq!(blocking_state_changes.get(), 0);
        assert_eq!(
            block.read(&app, |block, _| block.accept_error.clone()),
            Some("Choose a model.".to_string())
        );
    });
}

#[test]
fn confirming_a_search_result_returns_focus_to_the_acceptance_card() {
    App::test((), |mut app| async move {
        let (block, _) = test_block(&mut app, &request("oz"));
        block.update(&mut app, |block, ctx| {
            block.open_page(ConfigPage::Model, ctx);
        });
        let window_id = app.read(|ctx| block.window_id(ctx));
        let selector = app.read(|ctx| block.as_ref(ctx).selector.clone());
        selector.update(&mut app, |selector, ctx| {
            selector.handle_action(&TuiOptionSelectorAction::FocusSearchAndInsert('a'), ctx);
        });
        assert_ne!(app.focused_view_id(window_id), Some(block.id()));

        selector.update(&mut app, |selector, ctx| {
            selector.handle_action(&TuiOptionSelectorAction::SelectItem(0), ctx);
        });

        assert_eq!(
            block.read(&app, |block, _| block.mode),
            CardMode::Acceptance
        );
        assert_eq!(app.focused_view_id(window_id), Some(block.id()));
    });
}

#[test]
fn background_page_invalidation_does_not_take_focus() {
    App::test((), |mut app| async move {
        let (block, _) = test_block(&mut app, &request("oz"));
        block.update(&mut app, |block, ctx| {
            block.open_page(ConfigPage::Model, ctx);
        });
        let window_id = block.read(&app, |_, ctx| block.window_id(ctx));
        let focus_target = app.update(|ctx| ctx.add_tui_view(window_id, |_| TestHostView));
        focus_target.update(&mut app, |_, ctx| ctx.focus_self());

        block.update(&mut app, |block, ctx| {
            block.return_to_acceptance(ctx);
        });

        assert!(app.read(|ctx| focus_target.is_focused(ctx)));
        assert_eq!(
            block.read(&app, |block, _| block.mode),
            CardMode::Acceptance
        );
    });
}
#[test]
fn accepting_dispatches_once_and_releases_focus() {
    App::test((), |mut app| async move {
        let request = request("oz");
        let (block, controller) = test_block(&mut app, &request);
        assert!(app.read(|ctx| block.as_ref(ctx).is_awaiting_confirmation(ctx)));

        act(&mut app, &block, TuiOrchestrationBlockAction::Accept);
        act(&mut app, &block, TuiOrchestrationBlockAction::Accept);
        act(&mut app, &block, TuiOrchestrationBlockAction::Reject);

        assert_eq!(controller.executed_requests.borrow().as_slice(), &[request]);
        assert!(app.read(|ctx| !block.as_ref(ctx).is_awaiting_confirmation(ctx)));
    });
}
