use warp_core::features::FeatureFlag;
use warpui::App;

use super::*;
use crate::ai::agent::AIAgentInput;
use crate::ai::blocklist::agent_view::AgentViewEntryOrigin;
use crate::ai::blocklist::{QueuedQuery, QueuedQueryOrigin};
use crate::test_util::terminal::{add_window_with_terminal, initialize_app_for_terminal_view};

/// The text of every `UserQuery` input across `id`'s root-task exchanges, in the order they
/// were appended to history.
fn user_queries_in_order(history: &BlocklistAIHistoryModel, id: AIConversationId) -> Vec<String> {
    history
        .conversation(&id)
        .unwrap()
        .root_task_exchanges()
        .flat_map(|exchange| exchange.input.iter())
        .filter_map(|input| match input {
            AIAgentInput::UserQuery { query, .. } => Some(query.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn prompts_queued_before_the_initial_prompt_are_dispatched_one_at_a_time() {
    App::test((), |mut app| async move {
        initialize_app_for_terminal_view(&mut app);
        let _agent_view = FeatureFlag::AgentView.override_enabled(true);
        let terminal = add_window_with_terminal(&mut app, None);
        let controller = terminal.read(&app, |terminal, _| terminal.ai_controller().clone());
        let id = controller.update(&mut app, |controller, ctx| {
            let id = controller.bind_native_prompt_conversation(None, ctx);
            QueuedQueryModel::handle(ctx).update(ctx, |queue, ctx| {
                queue.append(
                    id,
                    QueuedQuery::new("prompt2".into(), QueuedQueryOrigin::QueueSlashCommand),
                    ctx,
                );
            });
            QueuedQueryModel::handle(ctx).update(ctx, |queue, ctx| {
                queue.append(
                    id,
                    QueuedQuery::new("prompt3".into(), QueuedQueryOrigin::QueueSlashCommand),
                    ctx,
                );
            });
            assert_eq!(
                QueuedQueryModel::as_ref(ctx)
                    .queue(id)
                    .iter()
                    .map(QueuedQuery::text)
                    .collect::<Vec<_>>(),
                vec!["prompt2", "prompt3"],
                "both should be held behind the not-yet-sent initial prompt"
            );
            id
        });
        terminal.update(&mut app, |terminal, ctx| {
            terminal.enter_agent_view(None, Some(id), AgentViewEntryOrigin::Cli, ctx);
        });

        // Mirrors what `AgentDriver::execute_run` does: send the initial prompt, then dispatch
        // the head of the backlog.
        controller.update(&mut app, |controller, ctx| {
            controller.send_user_query_in_conversation("prompt1".into(), id, ctx);
            controller.dispatch_queued_warp_agent_prompt(id, ctx);
        });

        QueuedQueryModel::handle(&app).read(&app, |queue, _| {
            assert_eq!(
                queue
                    .queue(id)
                    .iter()
                    .map(QueuedQuery::text)
                    .collect::<Vec<_>>(),
                vec!["prompt3"],
                "only the head row (prompt2) should have been dispatched; prompt3 waits for the \
                 next natural boundary or the conversation going idle again"
            );
        });
        BlocklistAIHistoryModel::handle(&app).read(&app, |history, _| {
            assert_eq!(
                user_queries_in_order(history, id),
                vec!["prompt1".to_owned(), "prompt2".to_owned()],
                "prompt1 and prompt2 should both have been sent, each as its own exchange"
            );
        });
        controller.read(&app, |controller, ctx| {
            let streams = controller
                .in_flight_response_streams
                .stream_ids_for_conversation(id, ctx);
            assert_eq!(
                streams.len(),
                1,
                "prompt2's turn should be active; prompt1's was interrupted the same way a \
                 rapid live follow-up interrupts a prior turn"
            );
        });
    });
}

#[test]
fn dispatch_queued_warp_agent_prompt_respects_fifo_order_across_mixed_row_kinds() {
    // Regression test: the automatic (head-only) dispatch path must not skip rows -- the prompt
    // at the head of the queue is the one dispatched, and the row behind it keeps waiting.
    App::test((), |mut app| async move {
        initialize_app_for_terminal_view(&mut app);
        let _agent_view = FeatureFlag::AgentView.override_enabled(true);
        let terminal = add_window_with_terminal(&mut app, None);
        let controller = terminal.read(&app, |terminal, _| terminal.ai_controller().clone());
        let id = controller.update(&mut app, |controller, ctx| {
            let id = controller.bind_native_prompt_conversation(None, ctx);
            QueuedQueryModel::handle(ctx).update(ctx, |queue, ctx| {
                queue.append(
                    id,
                    QueuedQuery::new("local prompt".into(), QueuedQueryOrigin::QueueSlashCommand),
                    ctx,
                );
            });
            QueuedQueryModel::handle(ctx).update(ctx, |queue, ctx| {
                queue.append(
                    id,
                    QueuedQuery::new("toggled prompt".into(), QueuedQueryOrigin::AutoQueueToggle),
                    ctx,
                );
            });
            id
        });
        terminal.update(&mut app, |terminal, ctx| {
            terminal.enter_agent_view(None, Some(id), AgentViewEntryOrigin::Cli, ctx);
        });

        controller.update(&mut app, |controller, ctx| {
            controller.send_user_query_in_conversation("initial".into(), id, ctx);
            controller.dispatch_queued_warp_agent_prompt(id, ctx);
        });

        QueuedQueryModel::handle(&app).read(&app, |queue, _| {
            assert_eq!(
                queue
                    .queue(id)
                    .iter()
                    .map(QueuedQuery::text)
                    .collect::<Vec<_>>(),
                vec!["toggled prompt"],
                "the prompt at the head should have been dispatched, in FIFO order; the row \
                 behind it should still be waiting"
            );
        });
        BlocklistAIHistoryModel::handle(&app).read(&app, |history, _| {
            assert_eq!(
                user_queries_in_order(history, id),
                vec!["initial".to_owned(), "local prompt".to_owned()],
            );
        });
    });
}

#[test]
fn bind_native_prompt_conversation_reuses_the_restored_conversation() {
    App::test((), |mut app| async move {
        initialize_app_for_terminal_view(&mut app);
        let terminal = add_window_with_terminal(&mut app, None);
        terminal.update(&mut app, |terminal, ctx| {
            let restored = BlocklistAIHistoryModel::handle(ctx).update(ctx, |history, ctx| {
                history.start_new_conversation(terminal.id(), false, false, false, ctx)
            });
            terminal.ai_controller().update(ctx, |controller, ctx| {
                assert_eq!(
                    controller.bind_native_prompt_conversation(Some(restored), ctx),
                    restored
                );
                assert_eq!(
                    controller.bind_native_prompt_conversation(None, ctx),
                    restored
                );
                QueuedQueryModel::handle(ctx).update(ctx, |queue, ctx| {
                    queue.append(
                        restored,
                        QueuedQuery::new("followup".into(), QueuedQueryOrigin::QueueSlashCommand),
                        ctx,
                    );
                });
                let row = &QueuedQueryModel::as_ref(ctx).queue(restored)[0];
                assert_eq!(row.text(), "followup");
                assert_eq!(row.origin(), QueuedQueryOrigin::QueueSlashCommand);
                assert_eq!(
                    BlocklistAIHistoryModel::as_ref(ctx)
                        .conversation(&restored)
                        .unwrap()
                        .exchange_count(),
                    0
                );
            });
        });
    });
}

#[test]
fn native_initial_prompt_uses_its_bound_conversation_without_agent_view() {
    App::test((), |mut app| async move {
        initialize_app_for_terminal_view(&mut app);
        let _agent_view = FeatureFlag::AgentView.override_enabled(false);
        let terminal = add_window_with_terminal(&mut app, None);
        terminal.update(&mut app, |terminal, ctx| {
            terminal.ai_controller().update(ctx, |controller, ctx| {
                let id = controller.bind_native_prompt_conversation(None, ctx);
                QueuedQueryModel::handle(ctx).update(ctx, |queue, ctx| {
                    queue.append(
                        id,
                        QueuedQuery::new("followup".into(), QueuedQueryOrigin::QueueSlashCommand),
                        ctx,
                    );
                });
                controller.send_ai_input_with_context(
                    |context| AIAgentInput::StartFromAmbientRunPrompt {
                        ambient_run_id: "550e8400-e29b-41d4-a716-446655440a00".into(),
                        context,
                        runtime_skill: None,
                        attachments_dir: None,
                    },
                    ctx,
                );
                assert_eq!(
                    BlocklistAIHistoryModel::as_ref(ctx)
                        .conversation(&id)
                        .unwrap()
                        .exchange_count(),
                    1
                );
                // The initial send finishes the setup barrier immediately (it does not wait for
                // this turn to complete); the queued follow-up is left untouched until something
                // explicitly drains it (`AgentDriver::execute_run` does so right after this send
                // in production).
                assert!(!QueuedQueryModel::as_ref(ctx).is_dispatch_blocked(id));
                assert_eq!(QueuedQueryModel::as_ref(ctx).queue(id).len(), 1);
            });
        });
    });
}

#[test]
fn unbind_native_prompt_conversation_releases_the_setup_barrier() {
    // Regression test: unbinding while setup never finished must not leave the conversation
    // permanently dispatch-blocked, since nothing else would ever release that barrier.
    App::test((), |mut app| async move {
        initialize_app_for_terminal_view(&mut app);
        let terminal = add_window_with_terminal(&mut app, None);
        terminal.update(&mut app, |terminal, ctx| {
            terminal.ai_controller().update(ctx, |controller, ctx| {
                let id = controller.bind_native_prompt_conversation(None, ctx);
                assert!(QueuedQueryModel::as_ref(ctx).is_dispatch_blocked(id));

                controller.unbind_native_prompt_conversation(ctx);

                assert!(!QueuedQueryModel::as_ref(ctx).is_dispatch_blocked(id));
                assert!(!QueuedQueryModel::as_ref(ctx).has_pending_native_injections(id));
            });
        });
    });
}

#[test]
fn unbind_native_prompt_conversation_drops_any_prompts_still_queued() {
    // Covers rows queued from two different origins against the same native-bound conversation --
    // unbinding must clear the whole queue, not a subset of it.
    App::test((), |mut app| async move {
        initialize_app_for_terminal_view(&mut app);
        let terminal = add_window_with_terminal(&mut app, None);
        terminal.update(&mut app, |terminal, ctx| {
            terminal.ai_controller().update(ctx, |controller, ctx| {
                let id = controller.bind_native_prompt_conversation(None, ctx);
                QueuedQueryModel::handle(ctx).update(ctx, |queue, ctx| {
                    queue.append(
                        id,
                        QueuedQuery::new("pending".into(), QueuedQueryOrigin::AutoQueueToggle),
                        ctx,
                    );
                });
                QueuedQueryModel::handle(ctx).update(ctx, |queue, ctx| {
                    queue.append(
                        id,
                        QueuedQuery::new(
                            "local pending".into(),
                            QueuedQueryOrigin::QueueSlashCommand,
                        ),
                        ctx,
                    );
                });
                assert_eq!(QueuedQueryModel::as_ref(ctx).queue(id).len(), 2);

                controller.unbind_native_prompt_conversation(ctx);

                assert_eq!(controller.native_prompt_conversation_id(), None);
                assert!(!QueuedQueryModel::as_ref(ctx).has_queue(id));
                assert_eq!(
                    BlocklistAIHistoryModel::as_ref(ctx)
                        .conversation(&id)
                        .unwrap()
                        .exchange_count(),
                    0
                );
            });
        });
    });
}
