use std::cell::RefCell;
use std::rc::Rc;

use warp::tui_export::{
    AIConversationId, AmbientAgentTaskId, BlocklistAIHistoryModel, Harness,
    StartAgentExecutionMode, StartAgentExecutor, StartAgentExecutorEvent, StartAgentOutcome,
    StartAgentRequest, register_tui_session_view_test_singletons,
};
use warp_core::features::FeatureFlag;
use warpui::platform::WindowStyle;
use warpui::{AddWindowOptions, ModelHandle, ReadModel, SingletonEntity as _, UpdateModel};
use warpui_core::{App, WindowId};

use super::{
    MaterializedLocalOzChildSession, ORCHESTRATOR_TAB_LABEL, TuiOrchestrationEvent,
    TuiOrchestrationModel,
};
use crate::root_view::RootTuiView;
use crate::session_registry::{TuiSessionId, TuiSessionView, TuiSessions};
use crate::tab_bar::TuiTabBarNavigationDirection;
use crate::test_fixtures::{add_test_semantic_selection, add_test_terminal_session};

struct OrchestrationFixture {
    sessions: ModelHandle<TuiSessions>,
    window_id: WindowId,
}

/// Boots the container + root + orchestration model wiring (no live PTYs).
fn orchestration_fixture(app: &mut App) -> OrchestrationFixture {
    orchestration_fixture_with_session_materialization(app, true)
}

fn orchestration_fixture_with_session_materialization(
    app: &mut App,
    materialize_sessions: bool,
) -> OrchestrationFixture {
    register_tui_session_view_test_singletons(app);
    add_test_semantic_selection(app);
    app.update(crate::autoupdate::TuiAutoupdater::register);
    let (window_id, root) = app.update(|ctx| {
        ctx.add_tui_window(
            AddWindowOptions {
                window_style: WindowStyle::NotStealFocus,
                ..Default::default()
            },
            RootTuiView::new,
        )
    });
    let sessions = app.add_singleton_model(|_| TuiSessions::new_for_test());
    root.update(app, |_, ctx| {
        ctx.subscribe_to_model(&sessions, |_, _, _, ctx| ctx.notify());
    });
    let orchestration = app.update(TuiOrchestrationModel::register);
    if materialize_sessions {
        app.update(|ctx| TuiSessions::wire_orchestration(&sessions, &orchestration, ctx));
    }
    OrchestrationFixture {
        sessions,
        window_id,
    }
}

fn add_child_session(
    app: &mut App,
    fixture: &OrchestrationFixture,
    parent_conversation_id: AIConversationId,
    name: &str,
) -> (TuiSessionId, AIConversationId) {
    let (session, manager) = add_test_terminal_session(app, fixture.window_id);
    let session_id = app.update(|ctx| {
        TuiSessions::register_session(&fixture.sessions, session, manager, false, ctx)
    });
    let conversation_id = app.update(|ctx| {
        BlocklistAIHistoryModel::handle(ctx).update(ctx, |history, ctx| {
            let conversation_id = history.start_new_child_conversation(
                session_id.surface_id(),
                name.to_owned(),
                parent_conversation_id,
                Some(Harness::Oz),
                false,
                ctx,
            );
            history.set_active_conversation_id(conversation_id, session_id.surface_id(), ctx);
            conversation_id
        })
    });
    (session_id, conversation_id)
}

/// Registers a child conversation on a fresh local terminal session and wires it
/// into the orchestration model, mirroring the local child restore path.
fn add_local_child_session(
    app: &mut App,
    fixture: &OrchestrationFixture,
    parent_conversation_id: AIConversationId,
    name: &str,
) -> (AIConversationId, warpui::EntityId) {
    let (session, manager) = add_test_terminal_session(app, fixture.window_id);
    let session_id = app.update(|ctx| {
        TuiSessions::register_session(&fixture.sessions, session, manager, false, ctx)
    });
    let conversation_id = app.update(|ctx| {
        BlocklistAIHistoryModel::handle(ctx).update(ctx, |history, ctx| {
            history.start_new_child_conversation(
                session_id.surface_id(),
                name.to_owned(),
                parent_conversation_id,
                Some(Harness::Oz),
                false,
                ctx,
            )
        })
    });
    app.update(|ctx| {
        TuiOrchestrationModel::handle(ctx).update(ctx, |model, ctx| {
            model.register_restored_local_oz_child_session(session_id, conversation_id, ctx);
        })
    });
    (conversation_id, session_id.surface_id())
}

/// Registers a session with a live active conversation.
fn add_dispatching_session(
    app: &mut App,
    fixture: &OrchestrationFixture,
    focus: bool,
) -> TuiSessionId {
    let (session, manager) = add_test_terminal_session(app, fixture.window_id);
    let session_id = app.update(|ctx| {
        TuiSessions::register_session(&fixture.sessions, session, manager, focus, ctx)
    });
    app.update(|ctx| {
        BlocklistAIHistoryModel::handle(ctx).update(ctx, |history, ctx| {
            let conversation_id =
                history.start_new_conversation(session_id.surface_id(), false, false, false, ctx);
            history.set_active_conversation_id(conversation_id, session_id.surface_id(), ctx);
        });
    });
    session_id
}
/// Creates a standalone executor and relays its frontend materialization
/// events into the coordinator.
fn add_relayed_executor(
    app: &mut App,
    parent_session_id: TuiSessionId,
) -> ModelHandle<StartAgentExecutor> {
    let executor = app.add_model(StartAgentExecutor::new);
    app.update(|ctx| {
        let orchestration = TuiOrchestrationModel::handle(ctx);
        ctx.subscribe_to_model(&executor, move |_, event, ctx| {
            orchestration.update(ctx, |orchestration, ctx| match event {
                StartAgentExecutorEvent::CreateAgent(request) => {
                    orchestration.dispatch_create_agent(
                        parent_session_id,
                        (**request).clone(),
                        None,
                        ctx,
                    );
                }
                StartAgentExecutorEvent::CleanupFailedChildLaunch { conversation_id } => {
                    orchestration.cleanup_child(conversation_id, ctx);
                }
            });
        });
    });
    executor
}

/// Dispatches a StartAgent request through the session's executor and
/// returns the resolved outcome (the orchestration model resolves
/// unsupported modes synchronously within the same effect flush).
fn dispatch_and_recv(
    app: &mut App,
    session_id: TuiSessionId,
    executor: &ModelHandle<StartAgentExecutor>,
    execution_mode: StartAgentExecutionMode,
) -> (AIConversationId, StartAgentOutcome) {
    let parent_conversation_id = app.read(|ctx| {
        warp::tui_export::BlocklistAIHistoryModel::as_ref(ctx)
            .active_conversation(session_id.surface_id())
            .expect("fixture registered an active conversation")
            .id()
    });
    let receiver = app.update_model(executor, |executor, ctx| {
        executor.dispatch(
            "researcher".to_string(),
            "research the codebase".to_string(),
            execution_mode,
            None,
            parent_conversation_id,
            Some("parent-run-1".to_string()),
            ctx,
        )
    });
    (
        parent_conversation_id,
        receiver
            .try_recv()
            .expect("unsupported-mode dispatches resolve before the update returns"),
    )
}

fn assert_error_containing(outcome: StartAgentOutcome, needle: &str) {
    match outcome {
        StartAgentOutcome::Error(message) => {
            assert!(message.contains(needle), "unexpected error: {message}");
        }
        StartAgentOutcome::Started { agent_id } => {
            panic!("expected an error outcome, got Started({agent_id})");
        }
    }
}

fn assert_failed_launch_cleaned_up(
    app: &App,
    fixture: &OrchestrationFixture,
    parent_conversation_id: AIConversationId,
    expected_session_count: usize,
) {
    app.read(|ctx| {
        let history = BlocklistAIHistoryModel::as_ref(ctx);
        assert!(
            history
                .child_conversation_ids_of(&parent_conversation_id)
                .is_empty()
        );
        assert!(
            TuiOrchestrationModel::as_ref(ctx)
                .event_consumers_by_session
                .is_empty()
        );
    });
    assert_eq!(
        app.read_model(&fixture.sessions, |sessions, _| sessions.len()),
        expected_session_count,
    );
}

/// Regression for QUALITY-1902 (the TUI counterpart of QUALITY-1897):
/// `register_local_oz_child_session` must index the run id through
/// `assign_run_id_for_conversation`, not a bare `set_task_id`, so the SSE
/// remote-child placeholder path's idempotency check
/// (`conversation_id_for_agent_id`) can see it immediately. Drives
/// `register_local_oz_child_session` itself (not just the shared helper it
/// calls), so a regression at that call site fails this test.
#[test]
fn local_oz_child_session_indexes_run_id_immediately() {
    App::test((), |mut app| async move {
        let fixture = orchestration_fixture(&mut app);
        let parent_session_id = add_dispatching_session(&mut app, &fixture, true);
        let parent_conversation_id = read_active_conversation_id(&app, parent_session_id);

        let (child_view, child_manager) = add_test_terminal_session(&mut app, fixture.window_id);
        let child_session_id = app.update(|ctx| {
            TuiSessions::register_session(
                &fixture.sessions,
                child_view.clone(),
                child_manager,
                false,
                ctx,
            )
        });

        let task_id: AmbientAgentTaskId = "44444444-4444-4444-4444-444444444444".parse().unwrap();
        let request = StartAgentRequest {
            id: Default::default(),
            name: "verify-child".to_string(),
            prompt: "echo hello".to_string(),
            execution_mode: StartAgentExecutionMode::Local {
                harness_type: None,
                model_id: None,
            },
            lifecycle_subscription: None,
            parent_conversation_id,
            parent_run_id: Some("parent-run-1".to_string()),
        };
        app.update(|ctx| {
            TuiOrchestrationModel::handle(ctx).update(ctx, |orchestration, ctx| {
                orchestration.register_local_oz_child_session(
                    MaterializedLocalOzChildSession {
                        parent_session_id,
                        session_id: child_session_id,
                        session_view: child_view,
                        request,
                        model_id: None,
                        task_id,
                        conversation_name: "verify-child".to_string(),
                    },
                    ctx,
                );
            });
        });

        app.read(|ctx| {
            let history = BlocklistAIHistoryModel::as_ref(ctx);
            let child_ids = history.child_conversation_ids_of(&parent_conversation_id);
            assert_eq!(
                child_ids.len(),
                1,
                "expected exactly one materialized child"
            );
            assert_eq!(
                history.conversation_id_for_agent_id(&task_id.to_string()),
                Some(child_ids[0]),
                "run id must resolve immediately after register_local_oz_child_session"
            );
        });
    });
}

#[test]
fn local_harness_children_fail_cleanly() {
    App::test((), |mut app| async move {
        let fixture = orchestration_fixture(&mut app);
        let session_id = add_dispatching_session(&mut app, &fixture, true);
        let executor = add_relayed_executor(&mut app, session_id);

        let (parent_conversation_id, outcome) = dispatch_and_recv(
            &mut app,
            session_id,
            &executor,
            StartAgentExecutionMode::Local {
                harness_type: Some("claude".to_string()),
                model_id: None,
            },
        );
        assert_error_containing(outcome, "aren't supported in Warp Agent CLI yet");
        assert_failed_launch_cleaned_up(&app, &fixture, parent_conversation_id, 1);
    });
}

#[test]
fn snapshot_is_shared_across_tree_and_filters_conversations_without_sessions() {
    App::test((), |mut app| async move {
        let fixture = orchestration_fixture(&mut app);
        let parent_session_id = add_dispatching_session(&mut app, &fixture, true);
        let parent_conversation_id = app.read(|ctx| {
            BlocklistAIHistoryModel::as_ref(ctx)
                .active_conversation(parent_session_id.surface_id())
                .expect("parent conversation")
                .id()
        });
        let (first_session_id, first_child_id) =
            add_child_session(&mut app, &fixture, parent_conversation_id, "first-child");
        let (second_session_id, second_child_id) =
            add_child_session(&mut app, &fixture, parent_conversation_id, "second-child");
        app.update(|ctx| {
            BlocklistAIHistoryModel::handle(ctx).update(ctx, |history, ctx| {
                history.start_new_child_conversation(
                    warpui::EntityId::new(),
                    "missing-session".to_owned(),
                    parent_conversation_id,
                    Some(Harness::Oz),
                    false,
                    ctx,
                );
            });
        });

        app.read(|ctx| {
            let model = TuiOrchestrationModel::as_ref(ctx);
            let parent = model
                .snapshot(parent_conversation_id, ctx)
                .expect("parent has navigable children");
            let child = model
                .snapshot(first_child_id, ctx)
                .expect("child resolves the same tree");
            assert_eq!(parent.root_conversation_id, parent_conversation_id);
            assert_eq!(child.root_conversation_id, parent_conversation_id);
            assert_eq!(
                parent
                    .children
                    .iter()
                    .map(|child| child.conversation_id)
                    .collect::<Vec<_>>(),
                vec![first_child_id, second_child_id]
            );
            assert_eq!(
                parent
                    .children
                    .iter()
                    .map(|child| child.spawn_index)
                    .collect::<Vec<_>>(),
                vec![0, 1]
            );
        });
        app.update(|ctx| {
            let selected = TuiOrchestrationModel::handle(ctx).update(ctx, |model, ctx| {
                model.focus_conversation_session(second_child_id, ctx)
            });
            assert_eq!(selected, Some(second_session_id));
        });
        app.read(|ctx| {
            let snapshot = TuiOrchestrationModel::as_ref(ctx)
                .snapshot(second_child_id, ctx)
                .expect("tab snapshot");
            assert_eq!(snapshot.page_anchor, Some(first_child_id));
            assert!(snapshot.reveal_selected);
        });
        app.update(|ctx| {
            TuiOrchestrationModel::handle(ctx).update(ctx, |model, ctx| {
                model.set_explicit_page(parent_conversation_id, second_child_id, ctx);
            });
        });
        app.read(|ctx| {
            let snapshot = TuiOrchestrationModel::as_ref(ctx)
                .snapshot(parent_conversation_id, ctx)
                .expect("tab snapshot");
            assert_eq!(snapshot.page_anchor, Some(second_child_id));
            assert!(!snapshot.reveal_selected);
        });

        app.update(|ctx| {
            let selected = TuiOrchestrationModel::handle(ctx).update(ctx, |model, ctx| {
                model.focus_conversation_session(first_child_id, ctx)
            });
            assert_eq!(selected, Some(first_session_id));
        });
        app.read(|ctx| {
            let snapshot = TuiOrchestrationModel::as_ref(ctx)
                .snapshot(first_child_id, ctx)
                .expect("tab snapshot");
            assert_eq!(
                TuiSessions::as_ref(ctx).focused_session_id(),
                Some(first_session_id)
            );
            assert_eq!(snapshot.page_anchor, Some(first_child_id));
            assert!(snapshot.reveal_selected);
        });
    });
}

#[test]
fn kill_child_agent_removes_session_and_conversation_from_map() {
    // AC 6 / TuiSessions removal: `kill_child_agent` must delete the child
    // conversation from history and remove the retained TUI session from the
    // session registry.
    App::test((), |mut app| async move {
        let fixture = orchestration_fixture(&mut app);
        let parent_session_id = add_dispatching_session(&mut app, &fixture, true);
        let parent_conversation_id = app.read(|ctx| {
            BlocklistAIHistoryModel::as_ref(ctx)
                .active_conversation(parent_session_id.surface_id())
                .unwrap()
                .id()
        });
        // Register a child with full orchestration-model wiring so the child is
        // in `child_session_by_conversation` and its session is in `TuiSessions`.
        let (child_conversation_id, child_surface_id) =
            add_local_child_session(&mut app, &fixture, parent_conversation_id, "researcher");

        // Confirm the child is registered before the kill.
        let initial_session_count = app.read_model(&fixture.sessions, |sessions, _| sessions.len());
        assert_eq!(
            initial_session_count, 2,
            "parent + child sessions before kill"
        );
        app.read(|ctx| {
            assert!(
                TuiSessions::as_ref(ctx)
                    .session_id_for_surface(child_surface_id)
                    .is_some(),
                "child session must be registered before kill"
            );
            assert!(
                BlocklistAIHistoryModel::as_ref(ctx)
                    .conversation(&child_conversation_id)
                    .is_some(),
                "child conversation must exist before kill"
            );
        });

        // Kill the child through the orchestration model.
        app.update(|ctx| {
            TuiOrchestrationModel::handle(ctx).update(ctx, |model, ctx| {
                model.kill_child_agent(child_conversation_id, ctx);
            });
        });

        // After kill: conversation is gone from history, session is removed.
        app.read(|ctx| {
            assert!(
                BlocklistAIHistoryModel::as_ref(ctx)
                    .conversation(&child_conversation_id)
                    .is_none(),
                "child conversation must be deleted from history after kill"
            );
            assert!(
                TuiSessions::as_ref(ctx)
                    .session_id_for_surface(child_surface_id)
                    .is_none(),
                "child session must be removed from TuiSessions after kill"
            );
            assert!(
                BlocklistAIHistoryModel::as_ref(ctx)
                    .conversation(&parent_conversation_id)
                    .is_some(),
                "parent conversation must survive child kill"
            );
        });
        assert_eq!(
            app.read_model(&fixture.sessions, |sessions, _| sessions.len()),
            1,
            "only the parent session should remain after kill"
        );
    });
}

#[test]
fn kill_descendant_agents_removes_nested_sessions_and_conversations() {
    App::test((), |mut app| async move {
        let fixture = orchestration_fixture(&mut app);
        let parent_session_id = add_dispatching_session(&mut app, &fixture, true);
        let parent_conversation_id = app.read(|ctx| {
            BlocklistAIHistoryModel::as_ref(ctx)
                .active_conversation(parent_session_id.surface_id())
                .unwrap()
                .id()
        });
        let (child_conversation_id, child_surface_id) =
            add_local_child_session(&mut app, &fixture, parent_conversation_id, "researcher");
        let (grandchild_conversation_id, grandchild_surface_id) = add_local_child_session(
            &mut app,
            &fixture,
            child_conversation_id,
            "nested-researcher",
        );

        app.update(|ctx| {
            TuiOrchestrationModel::handle(ctx).update(ctx, |model, ctx| {
                model.kill_descendant_agents(parent_conversation_id, ctx);
            });
        });

        app.read(|ctx| {
            let history = BlocklistAIHistoryModel::as_ref(ctx);
            assert!(history.conversation(&child_conversation_id).is_none());
            assert!(history.conversation(&grandchild_conversation_id).is_none());
            let sessions = TuiSessions::as_ref(ctx);
            assert!(sessions.session_id_for_surface(child_surface_id).is_none());
            assert!(
                sessions
                    .session_id_for_surface(grandchild_surface_id)
                    .is_none()
            );
            assert_eq!(sessions.focused_session_id(), Some(parent_session_id));
        });
        assert_eq!(
            app.read_model(&fixture.sessions, |sessions, _| sessions.len()),
            1
        );
    });
}
#[test]
fn failed_launch_cleanup_preserves_other_sessions() {
    App::test((), |mut app| async move {
        let fixture = orchestration_fixture(&mut app);
        let _ = add_dispatching_session(&mut app, &fixture, true);
        let background_session_id = add_dispatching_session(&mut app, &fixture, false);
        let executor = add_relayed_executor(&mut app, background_session_id);

        let (parent_conversation_id, outcome) = dispatch_and_recv(
            &mut app,
            background_session_id,
            &executor,
            StartAgentExecutionMode::Local {
                harness_type: Some("codex".to_string()),
                model_id: None,
            },
        );
        assert_error_containing(outcome, "aren't supported in Warp Agent CLI yet");
        assert_failed_launch_cleaned_up(&app, &fixture, parent_conversation_id, 2);
    });
}

// ---- Child-agent restoration (APP-5038) ------------------------------------

fn read_active_conversation_id(app: &App, session_id: TuiSessionId) -> AIConversationId {
    app.read(|ctx| {
        BlocklistAIHistoryModel::as_ref(ctx)
            .active_conversation(session_id.surface_id())
            .expect("session has an active conversation")
            .id()
    })
}

/// Seeds a hydrated child conversation under `parent_conversation_id` with a
/// stable run identity but no retained session, mimicking a startup-hydrated
/// orchestration child that has not yet been materialized.
fn seed_child_conversation(
    app: &mut App,
    parent_conversation_id: AIConversationId,
    name: &str,
    run_id: &str,
) -> AIConversationId {
    app.update(|ctx| {
        BlocklistAIHistoryModel::handle(ctx).update(ctx, |history, ctx| {
            let child_id = history.start_new_child_conversation(
                warpui::EntityId::new(),
                name.to_owned(),
                parent_conversation_id,
                Some(Harness::Oz),
                false,
                ctx,
            );
            if let Some(conversation) = history.conversation_mut(&child_id) {
                conversation.set_run_id(run_id.to_owned());
            }
            child_id
        })
    })
}
fn restore_descendants(
    app: &mut App,
    parent_conversation_id: AIConversationId,
    root_session_id: TuiSessionId,
) {
    app.update(|ctx| {
        TuiOrchestrationModel::handle(ctx).update(ctx, |model, ctx| {
            model.restore_descendant_sessions(parent_conversation_id, root_session_id, ctx);
        });
    });
}

fn snapshot_child_ids(app: &App, selected: AIConversationId) -> Option<Vec<AIConversationId>> {
    app.read(|ctx| {
        TuiOrchestrationModel::as_ref(ctx)
            .snapshot(selected, ctx)
            .map(|snapshot| {
                snapshot
                    .children
                    .iter()
                    .map(|child| child.conversation_id)
                    .collect()
            })
    })
}

#[test]
fn nested_child_sessions_project_subtree_rollups_and_stay_navigable() {
    let _flag = FeatureFlag::MultiLevelOrchestration.override_enabled(true);
    App::test((), |mut app| async move {
        let fixture = orchestration_fixture(&mut app);
        let parent_session_id = add_dispatching_session(&mut app, &fixture, true);
        let parent_conversation_id = read_active_conversation_id(&app, parent_session_id);

        let (child_id, _) =
            add_local_child_session(&mut app, &fixture, parent_conversation_id, "cloud-child");
        let (grandchild_id, _) =
            add_local_child_session(&mut app, &fixture, child_id, "cloud-grandchild");

        // Parent + both descendants are retained sessions. The root level shows
        // only the direct child, which carries a subtree rollup for the
        // grandchild.
        assert_eq!(
            snapshot_child_ids(&app, parent_conversation_id),
            Some(vec![child_id])
        );
        assert_eq!(
            app.read_model(&fixture.sessions, |sessions, _| sessions.len()),
            3
        );
        app.read(|ctx| {
            let snapshot = TuiOrchestrationModel::as_ref(ctx)
                .snapshot(parent_conversation_id, ctx)
                .expect("root level snapshot");
            assert_eq!(snapshot.anchor_conversation_id, parent_conversation_id);
            assert_eq!(snapshot.anchor_label, ORCHESTRATOR_TAB_LABEL);
            assert!(snapshot.anchor_status.is_some());
            assert!(snapshot.breadcrumbs.is_empty());
            let child = &snapshot.children[0];
            assert_eq!(
                child
                    .subtree_rollup
                    .as_ref()
                    .map(|rollup| rollup.descendant_count),
                Some(1),
                "the restored grandchild must roll up into the child's badge"
            );
        });

        // Selecting the group child re-anchors the bar to its level: the
        // grandchild becomes the row and a root breadcrumb leads back up.
        app.read(|ctx| {
            let snapshot = TuiOrchestrationModel::as_ref(ctx)
                .snapshot(child_id, ctx)
                .expect("drilled-in level snapshot");
            assert_eq!(snapshot.anchor_conversation_id, child_id);
            assert_eq!(snapshot.anchor_label, "cloud-child");
            assert_eq!(
                snapshot
                    .children
                    .iter()
                    .map(|child| child.conversation_id)
                    .collect::<Vec<_>>(),
                vec![grandchild_id]
            );
            assert_eq!(
                snapshot
                    .breadcrumbs
                    .iter()
                    .map(|breadcrumb| (breadcrumb.conversation_id, breadcrumb.label.as_str()))
                    .collect::<Vec<_>>(),
                vec![(parent_conversation_id, ORCHESTRATOR_TAB_LABEL)]
            );
        });

        // A grandchild leaf anchors its parent's level (same row).
        assert_eq!(
            snapshot_child_ids(&app, grandchild_id),
            Some(vec![grandchild_id])
        );

        // A nested grandchild keeps its own parent linkage in history.
        app.read(|ctx| {
            let history = BlocklistAIHistoryModel::as_ref(ctx);
            let grandchild = history.conversation(&grandchild_id).expect("grandchild");
            assert_eq!(
                history.resolved_parent_conversation_id_for_conversation(grandchild),
                Some(child_id)
            );
        });

        // Tab navigation resolves each child session.
        app.update(|ctx| {
            let selected = TuiOrchestrationModel::handle(ctx).update(ctx, |model, ctx| {
                model.focus_conversation_session(grandchild_id, ctx)
            });
            assert!(selected.is_some());
        });
    });
}

#[test]
fn snapshot_keeps_flat_projection_with_multi_level_disabled() {
    let _flag = FeatureFlag::MultiLevelOrchestration.override_enabled(false);
    App::test((), |mut app| async move {
        let fixture = orchestration_fixture(&mut app);
        let parent_session_id = add_dispatching_session(&mut app, &fixture, true);
        let parent_conversation_id = read_active_conversation_id(&app, parent_session_id);
        let (child_id, _) =
            add_local_child_session(&mut app, &fixture, parent_conversation_id, "cloud-child");
        let (grandchild_id, _) =
            add_local_child_session(&mut app, &fixture, child_id, "cloud-grandchild");
        // Flag off: every descendant renders as a flat sibling of the root
        // level, with no breadcrumbs, no anchor glyph, and no rollups.
        app.read(|ctx| {
            let snapshot = TuiOrchestrationModel::as_ref(ctx)
                .snapshot(grandchild_id, ctx)
                .expect("flat snapshot");
            assert_eq!(snapshot.anchor_conversation_id, parent_conversation_id);
            assert_eq!(snapshot.anchor_label, ORCHESTRATOR_TAB_LABEL);
            assert_eq!(snapshot.anchor_status, None);
            assert!(snapshot.breadcrumbs.is_empty());
            assert_eq!(
                snapshot
                    .children
                    .iter()
                    .map(|child| child.conversation_id)
                    .collect::<Vec<_>>(),
                vec![child_id, grandchild_id]
            );
            assert!(
                snapshot
                    .children
                    .iter()
                    .all(|child| child.subtree_rollup.is_none())
            );
        });
    });
}

#[test]
fn breadcrumbs_cap_at_root_plus_parent_at_depth_three() {
    let _flag = FeatureFlag::MultiLevelOrchestration.override_enabled(true);
    App::test((), |mut app| async move {
        let fixture = orchestration_fixture(&mut app);
        let parent_session_id = add_dispatching_session(&mut app, &fixture, true);
        let root_id = read_active_conversation_id(&app, parent_session_id);
        let (alpha_id, _) = add_local_child_session(&mut app, &fixture, root_id, "alpha");
        let (beta_id, _) = add_local_child_session(&mut app, &fixture, alpha_id, "beta");
        let (gamma_id, _) = add_local_child_session(&mut app, &fixture, beta_id, "gamma");

        // gamma is a leaf three levels down: the bar anchors its parent
        // (beta) and shows exactly two breadcrumbs — root plus parent's
        // parent — never the full ancestor chain.
        app.read(|ctx| {
            let snapshot = TuiOrchestrationModel::as_ref(ctx)
                .snapshot(gamma_id, ctx)
                .expect("depth-three snapshot");
            assert_eq!(snapshot.anchor_conversation_id, beta_id);
            assert_eq!(snapshot.anchor_label, "beta");
            assert_eq!(
                snapshot
                    .children
                    .iter()
                    .map(|child| child.conversation_id)
                    .collect::<Vec<_>>(),
                vec![gamma_id]
            );
            assert_eq!(
                snapshot
                    .breadcrumbs
                    .iter()
                    .map(|breadcrumb| (breadcrumb.conversation_id, breadcrumb.label.as_str()))
                    .collect::<Vec<_>>(),
                vec![(root_id, ORCHESTRATOR_TAB_LABEL), (alpha_id, "alpha"),]
            );
        });
    });
}

#[test]
fn sessionless_parents_are_filtered_from_chips_and_marked_non_navigable() {
    let _flag = FeatureFlag::MultiLevelOrchestration.override_enabled(true);
    App::test((), |mut app| async move {
        let fixture = orchestration_fixture(&mut app);
        let root_session_id = add_dispatching_session(&mut app, &fixture, true);
        let root_id = read_active_conversation_id(&app, root_session_id);

        // A loaded but sessionless intermediate (e.g. a restored non-Oz local
        // child the TUI cannot materialize).
        let sessionless_parent_id = app.update(|ctx| {
            BlocklistAIHistoryModel::handle(ctx).update(ctx, |history, ctx| {
                history.start_new_child_conversation(
                    warpui::EntityId::new(),
                    "claude-mid".to_owned(),
                    root_id,
                    Some(Harness::Claude),
                    false,
                    ctx,
                )
            })
        });
        let (_, session_backed_child_id) = add_child_session(
            &mut app,
            &fixture,
            sessionless_parent_id,
            "session-backed-child",
        );
        let (_, leaf_id) = add_child_session(&mut app, &fixture, session_backed_child_id, "leaf");

        app.read(|ctx| {
            let model = TuiOrchestrationModel::as_ref(ctx);
            // The leaf anchors its session-backed parent; the sessionless
            // grandparent contributes no breadcrumb chip — only the root
            // remains, so ascent stays reachable.
            let snapshot = model.snapshot(leaf_id, ctx).expect("leaf level snapshot");
            assert_eq!(snapshot.anchor_conversation_id, session_backed_child_id);
            assert!(snapshot.anchor_navigable);
            assert_eq!(
                snapshot
                    .breadcrumbs
                    .iter()
                    .map(|breadcrumb| breadcrumb.conversation_id)
                    .collect::<Vec<_>>(),
                vec![root_id],
                "a sessionless parent must not become a breadcrumb chip"
            );

            // A leaf directly under the sessionless parent still frames that
            // level, but the anchor is marked non-navigable so keyboard
            // navigation and clicks skip it.
            let snapshot = model
                .snapshot(session_backed_child_id, ctx)
                .expect("mid level snapshot");
            assert_eq!(snapshot.anchor_conversation_id, session_backed_child_id);
        });

        // Remove the leaf so session-backed-child becomes a leaf whose parent
        // is the sessionless conversation: the bar anchors the sessionless
        // parent and marks it non-navigable.
        app.update(|ctx| {
            TuiOrchestrationModel::handle(ctx).update(ctx, |model, ctx| {
                model.kill_child_agent(leaf_id, ctx);
            });
        });
        app.read(|ctx| {
            let snapshot = TuiOrchestrationModel::as_ref(ctx)
                .snapshot(session_backed_child_id, ctx)
                .expect("sessionless-anchor snapshot");
            assert_eq!(snapshot.anchor_conversation_id, sessionless_parent_id);
            assert!(!snapshot.anchor_navigable);
            assert_eq!(
                snapshot
                    .breadcrumbs
                    .iter()
                    .map(|breadcrumb| breadcrumb.conversation_id)
                    .collect::<Vec<_>>(),
                vec![root_id]
            );
        });
    });
}

#[test]
fn adjacent_tree_conversation_walks_the_whole_tree_and_wraps() {
    let _flag = FeatureFlag::MultiLevelOrchestration.override_enabled(true);
    App::test((), |mut app| async move {
        let fixture = orchestration_fixture(&mut app);
        let parent_session_id = add_dispatching_session(&mut app, &fixture, true);
        let root_id = read_active_conversation_id(&app, parent_session_id);
        let (child_id, _) = add_local_child_session(&mut app, &fixture, root_id, "cloud-child");
        let (grandchild_id, _) =
            add_local_child_session(&mut app, &fixture, child_id, "cloud-grandchild");

        app.read(|ctx| {
            let model = TuiOrchestrationModel::as_ref(ctx);
            // Tree order is root → child → grandchild, wrapping at the ends,
            // so Tab alone still reaches every agent at any depth.
            assert_eq!(
                model.adjacent_tree_conversation(root_id, TuiTabBarNavigationDirection::Next, ctx),
                Some(child_id)
            );
            assert_eq!(
                model.adjacent_tree_conversation(child_id, TuiTabBarNavigationDirection::Next, ctx),
                Some(grandchild_id)
            );
            assert_eq!(
                model.adjacent_tree_conversation(
                    grandchild_id,
                    TuiTabBarNavigationDirection::Next,
                    ctx
                ),
                Some(root_id)
            );
            assert_eq!(
                model.adjacent_tree_conversation(
                    root_id,
                    TuiTabBarNavigationDirection::Previous,
                    ctx
                ),
                Some(grandchild_id)
            );
        });
    });
}

#[test]
fn explicit_paging_is_tracked_per_level() {
    let _flag = FeatureFlag::MultiLevelOrchestration.override_enabled(true);
    App::test((), |mut app| async move {
        let fixture = orchestration_fixture(&mut app);
        let parent_session_id = add_dispatching_session(&mut app, &fixture, true);
        let root_id = read_active_conversation_id(&app, parent_session_id);
        let (first_child_id, _) =
            add_local_child_session(&mut app, &fixture, root_id, "first-child");
        let (second_child_id, _) =
            add_local_child_session(&mut app, &fixture, root_id, "second-child");
        let (grandchild_id, _) =
            add_local_child_session(&mut app, &fixture, first_child_id, "grandchild");

        // Page explicitly within the root level.
        app.update(|ctx| {
            TuiOrchestrationModel::handle(ctx).update(ctx, |model, ctx| {
                model.set_explicit_page(root_id, second_child_id, ctx);
            });
        });
        app.read(|ctx| {
            let root_level = TuiOrchestrationModel::as_ref(ctx)
                .snapshot(root_id, ctx)
                .expect("root level snapshot");
            assert_eq!(root_level.page_anchor, Some(second_child_id));
            assert!(!root_level.reveal_selected);
            // The drilled-in level under first-child is unaffected: it keeps
            // automatic reveal with its own first tab as the page anchor.
            let drilled = TuiOrchestrationModel::as_ref(ctx)
                .snapshot(first_child_id, ctx)
                .expect("drilled level snapshot");
            assert_eq!(drilled.anchor_conversation_id, first_child_id);
            assert_eq!(drilled.page_anchor, Some(grandchild_id));
            assert!(drilled.reveal_selected);
        });
    });
}

#[test]
fn kill_child_agent_subtree_removes_nested_descendants_with_the_child() {
    let _flag = FeatureFlag::MultiLevelOrchestration.override_enabled(true);
    App::test((), |mut app| async move {
        let fixture = orchestration_fixture(&mut app);
        let parent_session_id = add_dispatching_session(&mut app, &fixture, true);
        let parent_conversation_id = app.read(|ctx| {
            BlocklistAIHistoryModel::as_ref(ctx)
                .active_conversation(parent_session_id.surface_id())
                .unwrap()
                .id()
        });
        let (child_conversation_id, child_surface_id) =
            add_local_child_session(&mut app, &fixture, parent_conversation_id, "researcher");
        let (grandchild_conversation_id, grandchild_surface_id) = add_local_child_session(
            &mut app,
            &fixture,
            child_conversation_id,
            "nested-researcher",
        );

        // Killing the group child tears down the whole subtree deepest-first:
        // no orphaned grandchild session or conversation remains.
        app.update(|ctx| {
            TuiOrchestrationModel::handle(ctx).update(ctx, |model, ctx| {
                model.kill_child_agent_subtree(child_conversation_id, ctx);
            });
        });

        app.read(|ctx| {
            let history = BlocklistAIHistoryModel::as_ref(ctx);
            assert!(history.conversation(&child_conversation_id).is_none());
            assert!(history.conversation(&grandchild_conversation_id).is_none());
            assert!(
                history.conversation(&parent_conversation_id).is_some(),
                "the parent must survive the subtree kill"
            );
            let sessions = TuiSessions::as_ref(ctx);
            assert!(sessions.session_id_for_surface(child_surface_id).is_none());
            assert!(
                sessions
                    .session_id_for_surface(grandchild_surface_id)
                    .is_none()
            );
        });
        assert_eq!(
            app.read_model(&fixture.sessions, |sessions, _| sessions.len()),
            1
        );
    });
}

#[test]
fn restoring_parent_without_children_is_noop() {
    App::test((), |mut app| async move {
        let fixture = orchestration_fixture(&mut app);
        let parent_session_id = add_dispatching_session(&mut app, &fixture, true);
        let parent_conversation_id = read_active_conversation_id(&app, parent_session_id);

        restore_descendants(&mut app, parent_conversation_id, parent_session_id);

        assert_eq!(
            app.read_model(&fixture.sessions, |sessions, _| sessions.len()),
            1
        );
        assert_eq!(snapshot_child_ids(&app, parent_conversation_id), None);
    });
}

#[test]
fn restoring_parent_twice_does_not_duplicate_child_sessions() {
    App::test((), |mut app| async move {
        let fixture = orchestration_fixture(&mut app);
        let parent_session_id = add_dispatching_session(&mut app, &fixture, true);
        let parent_conversation_id = read_active_conversation_id(&app, parent_session_id);
        let (_, child_id) = add_child_session(&mut app, &fixture, parent_conversation_id, "child");

        // The child already has a session, so restoring the same tree repeatedly
        // is idempotent: no duplicate session or tab is created.
        restore_descendants(&mut app, parent_conversation_id, parent_session_id);
        restore_descendants(&mut app, parent_conversation_id, parent_session_id);
        assert_eq!(
            app.read_model(&fixture.sessions, |sessions, _| sessions.len()),
            2
        );
        assert_eq!(
            snapshot_child_ids(&app, parent_conversation_id),
            Some(vec![child_id])
        );
    });
}

#[test]
fn restore_asks_only_for_supported_local_child_sessions() {
    App::test((), |mut app| async move {
        // Materialization is deliberately unwired: this asserts the model's
        // restore decisions, not the terminal sessions they lead to.
        let fixture = orchestration_fixture_with_session_materialization(&mut app, false);
        let parent_session_id = add_dispatching_session(&mut app, &fixture, true);
        let parent_conversation_id = read_active_conversation_id(&app, parent_session_id);

        let restored = Rc::new(RefCell::new(Vec::<AIConversationId>::new()));
        let captured = restored.clone();
        app.update(|ctx| {
            ctx.subscribe_to_model(&TuiOrchestrationModel::handle(ctx), move |_, event, _| {
                if let TuiOrchestrationEvent::RestoreLocalChildSession { conversation, .. } = event
                {
                    captured.borrow_mut().push(conversation.id());
                }
            });
        });

        // A supported sibling that should restore normally.
        let supported_id = seed_child_conversation(
            &mut app,
            parent_conversation_id,
            "supported",
            "00000000-0000-0000-0000-000000000001",
        );
        // An explicit local non-Oz harness child the TUI cannot display.
        let non_oz_id = app.update(|ctx| {
            BlocklistAIHistoryModel::handle(ctx).update(ctx, |history, ctx| {
                history.start_new_child_conversation(
                    warpui::EntityId::new(),
                    "claude-child".to_owned(),
                    parent_conversation_id,
                    Some(Harness::Claude),
                    false,
                    ctx,
                )
            })
        });
        // A shared-session viewer child with no matching TUI view.
        let shared_viewer_id = app.update(|ctx| {
            BlocklistAIHistoryModel::handle(ctx).update(ctx, |history, ctx| {
                let id = history.start_new_child_conversation(
                    warpui::EntityId::new(),
                    "shared-viewer".to_owned(),
                    parent_conversation_id,
                    Some(Harness::Oz),
                    false,
                    ctx,
                );
                history
                    .conversation_mut(&id)
                    .expect("child exists")
                    .set_is_viewing_shared_session(true);
                id
            })
        });

        restore_descendants(&mut app, parent_conversation_id, parent_session_id);

        assert_eq!(restored.borrow().as_slice(), [supported_id]);
        assert_eq!(
            app.read_model(&fixture.sessions, |sessions, _| sessions.len()),
            1,
            "an unwired restore creates no sessions"
        );

        // The skipped children keep their history records (nothing deleted).
        app.read(|ctx| {
            let history = BlocklistAIHistoryModel::as_ref(ctx);
            assert!(history.conversation(&non_oz_id).is_some());
            assert!(history.conversation(&shared_viewer_id).is_some());
        });
    });
}

#[test]
fn discard_restored_descendant_sessions_removes_projections_without_deleting_records() {
    App::test((), |mut app| async move {
        let fixture = orchestration_fixture(&mut app);
        let parent_session_id = add_dispatching_session(&mut app, &fixture, true);
        let parent_conversation_id = read_active_conversation_id(&app, parent_session_id);
        let (child_id, _) =
            add_local_child_session(&mut app, &fixture, parent_conversation_id, "cloud-child");
        assert_eq!(
            app.read_model(&fixture.sessions, |sessions, _| sessions.len()),
            2
        );

        // When a different parent replaces the tree, the prior tree's restored
        // child-session projections are dropped without cancelling or deleting
        // the underlying conversation.
        app.update(|ctx| {
            TuiOrchestrationModel::handle(ctx).update(ctx, |model, ctx| {
                model.discard_restored_descendant_sessions(
                    parent_conversation_id,
                    parent_session_id,
                    ctx,
                );
            });
        });

        assert_eq!(
            app.read_model(&fixture.sessions, |sessions, _| sessions.len()),
            1
        );
        app.read(|ctx| {
            assert!(
                BlocklistAIHistoryModel::as_ref(ctx)
                    .conversation(&child_id)
                    .is_some(),
                "the child conversation record must be preserved after discard"
            );
        });
    });
}

#[test]
fn restored_local_oz_child_materializes_terminal_session_without_relaunch() {
    App::test((), |mut app| async move {
        let fixture = orchestration_fixture(&mut app);
        let parent_session_id = add_dispatching_session(&mut app, &fixture, true);
        let parent_conversation_id = read_active_conversation_id(&app, parent_session_id);

        // Seed a hydrated local Oz child (no retained session yet).
        let child_id = app.update(|ctx| {
            BlocklistAIHistoryModel::handle(ctx).update(ctx, |history, ctx| {
                history.start_new_child_conversation(
                    warpui::EntityId::new(),
                    "local-child".to_owned(),
                    parent_conversation_id,
                    Some(Harness::Oz),
                    false,
                    ctx,
                )
            })
        });

        // Materialize the child via the restore-only pieces on a fresh terminal
        // session: restore its transcript, then register it. This deliberately
        // does not call any launch/start-agent path, so the child is not
        // relaunched and no prompt is resent.
        let (child_view, child_manager) = add_test_terminal_session(&mut app, fixture.window_id);
        let child_session_id = app.update(|ctx| {
            TuiSessions::register_session(
                &fixture.sessions,
                child_view.clone(),
                child_manager,
                false,
                ctx,
            )
        });
        let child_conversation = app.read(|ctx| {
            BlocklistAIHistoryModel::as_ref(ctx)
                .conversation(&child_id)
                .cloned()
                .expect("child conversation is hydrated")
        });
        app.update(|ctx| {
            child_view.update(ctx, |view, ctx| {
                view.restore_orchestrated_child_conversation(child_conversation, ctx);
            });
        });
        app.update(|ctx| {
            TuiOrchestrationModel::handle(ctx).update(ctx, |model, ctx| {
                model.register_restored_local_oz_child_session(child_session_id, child_id, ctx);
            });
        });

        app.read(|ctx| {
            // The child is a full terminal session (not a lightweight cloud one).
            let session = TuiSessions::as_ref(ctx)
                .session(child_session_id)
                .expect("child session registered");
            assert!(matches!(session.view(), TuiSessionView::Terminal(_)));

            // It appears in the parent's orchestration snapshot with its
            // preserved agent name and parent linkage.
            let snapshot = TuiOrchestrationModel::as_ref(ctx)
                .snapshot(parent_conversation_id, ctx)
                .expect("child is navigable");
            let child = snapshot
                .children
                .iter()
                .find(|child| child.conversation_id == child_id)
                .expect("child has an orchestration tab");
            assert_eq!(child.label, "local-child");

            let history = BlocklistAIHistoryModel::as_ref(ctx);
            let conversation = history.conversation(&child_id).expect("child conversation");
            assert_eq!(
                history.resolved_parent_conversation_id_for_conversation(conversation),
                Some(parent_conversation_id)
            );
        });
    });
}
