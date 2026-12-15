use ai::agent::action::AskUserQuestionItem;
use ai::agent::action_result::{AskUserQuestionAnswerItem, AskUserQuestionResult};
use warpui::{App, EntityId, ModelHandle};

use super::*;
use crate::ai::agent::conversation::AIConversationId;
use crate::ai::agent::task::TaskId;
use crate::ai::agent::{AIAgentAction, AIAgentActionId, AIAgentActionResultType};
use crate::ai::blocklist::permissions::AskUserQuestionPermission;
use crate::ai::blocklist::{BlocklistAIHistoryModel, BlocklistAIPermissions};
use crate::ai::llms::LLMPreferences;
use crate::ai::mcp::templatable_manager::TemplatableMCPServerManager;
use crate::auth::AuthStateProvider;
use crate::network::NetworkStatus;
use crate::test_util::settings::initialize_settings_for_tests;
use crate::workspaces::user_workspaces::UserWorkspaces;

fn build_action(action_id: &str) -> AIAgentAction {
    AIAgentAction {
        id: AIAgentActionId::from(action_id.to_string()),
        action: AIAgentActionType::AskUserQuestion {
            questions: vec![AskUserQuestionItem {
                question_id: "q1".to_string(),
                question: "What should we use?".to_string(),
                question_type: ai::agent::action::AskUserQuestionType::MultipleChoice {
                    is_multiselect: false,
                    options: vec![],
                    supports_other: true,
                },
            }],
        },
        task_id: TaskId::new(format!("task-{action_id}")),
        requires_result: false,
    }
}

#[test]
fn should_autoexecute_returns_false_when_autoapprove_is_enabled_and_permission_always_blocks() {
    App::test((), |mut app| async move {
        let terminal_view_id = EntityId::new();
        let (history, permissions) = initialize_ask_user_question_test(&mut app);
        let executor = app.add_model(|_| AskUserQuestionExecutor::new(terminal_view_id));
        let action = build_action("ask-user-question");
        let conversation_id = history.update(&mut app, |history, ctx| {
            history.start_new_conversation(terminal_view_id, true, false, false, ctx)
        });

        permissions.update(&mut app, |permissions, ctx| {
            permissions.set_ask_user_question_permission(
                AskUserQuestionPermission::AlwaysAsk,
                terminal_view_id,
                ctx,
            );
        });

        let result = executor.update(&mut app, |executor, ctx| {
            let input = ExecuteActionInput {
                action: &action,
                conversation_id,
            };
            executor.should_autoexecute(input, ctx)
        });

        assert!(!result);
    });
}

fn initialize_ask_user_question_test(
    app: &mut App,
) -> (
    ModelHandle<BlocklistAIHistoryModel>,
    ModelHandle<BlocklistAIPermissions>,
) {
    initialize_settings_for_tests(app);
    let history = app.add_singleton_model(|_| BlocklistAIHistoryModel::new_for_test());
    app.add_singleton_model(|_| AuthStateProvider::new_for_test());
    app.add_singleton_model(|_| NetworkStatus::new());
    app.add_singleton_model(|_| TemplatableMCPServerManager::default());
    app.add_singleton_model(UserWorkspaces::default_mock);
    app.add_singleton_model(LLMPreferences::new);
    app.add_singleton_model(crate::ai::execution_profiles::AIExecutionProfilesModel::new);
    let permissions = app.add_singleton_model(BlocklistAIPermissions::new);
    permissions.update(app, |permissions, ctx| {
        permissions.set_ask_user_question_permission(
            AskUserQuestionPermission::AskExceptInAutoApprove,
            EntityId::new(),
            ctx,
        );
    });
    (history, permissions)
}

#[test]
fn should_autoexecute_returns_false_when_questions_are_allowed() {
    App::test((), |mut app| async move {
        let terminal_view_id = EntityId::new();
        initialize_ask_user_question_test(&mut app);
        let executor = app.add_model(|_| AskUserQuestionExecutor::new(terminal_view_id));
        let action = build_action("ask-user-question");
        let result = executor.update(&mut app, |executor, ctx| {
            let input = ExecuteActionInput {
                action: &action,
                conversation_id: AIConversationId::new(),
            };
            executor.should_autoexecute(input, ctx)
        });

        assert!(!result);
    });
}

#[test]
fn should_autoexecute_returns_true_when_autoapprove_is_enabled_and_permission_allows_override() {
    App::test((), |mut app| async move {
        let terminal_view_id = EntityId::new();
        let (history, _) = initialize_ask_user_question_test(&mut app);
        let executor = app.add_model(|_| AskUserQuestionExecutor::new(terminal_view_id));
        let action = build_action("ask-user-question");
        let conversation_id = history.update(&mut app, |history, ctx| {
            history.start_new_conversation(terminal_view_id, true, false, false, ctx)
        });
        let result = executor.update(&mut app, |executor, ctx| {
            let input = ExecuteActionInput {
                action: &action,
                conversation_id,
            };
            executor.should_autoexecute(input, ctx)
        });

        assert!(result);
    });
}

#[test]
fn execute_returns_sync_skipped_question_ids_when_autoapprove_is_enabled() {
    App::test((), |mut app| async move {
        let terminal_view_id = EntityId::new();
        let (history, _) = initialize_ask_user_question_test(&mut app);
        let executor = app.add_model(|_| AskUserQuestionExecutor::new(terminal_view_id));
        let action = build_action("ask-user-question");
        let conversation_id = history.update(&mut app, |history, ctx| {
            history.start_new_conversation(terminal_view_id, true, false, false, ctx)
        });

        let execution = executor.update(&mut app, |executor, ctx| {
            let input = ExecuteActionInput {
                action: &action,
                conversation_id,
            };
            let result: AnyActionExecution = executor.execute(input, ctx).into();
            result
        });

        assert!(matches!(
            execution,
            AnyActionExecution::Sync(AIAgentActionResultType::AskUserQuestion(
                AskUserQuestionResult::SkippedByAutoApprove { question_ids }
            )) if question_ids == vec!["q1".to_string()]
        ));
    });
}

#[test]
fn execute_returns_async_and_resolves_on_complete() {
    App::test((), |mut app| async move {
        let terminal_view_id = EntityId::new();
        initialize_ask_user_question_test(&mut app);
        let executor = app.add_model(|_| AskUserQuestionExecutor::new(terminal_view_id));
        let action = build_action("action-a");

        let execution = executor.update(&mut app, |executor, ctx| {
            let input = ExecuteActionInput {
                action: &action,
                conversation_id: AIConversationId::new(),
            };
            let result: AnyActionExecution = executor.execute(input, ctx).into();
            result
        });

        let AnyActionExecution::Async {
            execute_future,
            on_complete,
        } = execution
        else {
            panic!("expected async execution");
        };

        executor.update(&mut app, |executor, _| {
            executor.complete(vec![AskUserQuestionAnswerItem::Skipped {
                question_id: "q1".to_string(),
            }]);
        });

        let async_result = execute_future.await;
        let result = app.update(|ctx| on_complete(async_result, ctx));
        assert!(matches!(
            result,
            AIAgentActionResultType::AskUserQuestion(AskUserQuestionResult::Success { answers })
                if answers
                    == vec![AskUserQuestionAnswerItem::Skipped {
                        question_id: "q1".to_string(),
                    }]
        ));
    });
}

#[test]
fn cancel_resolves_as_cancelled() {
    App::test((), |mut app| async move {
        let terminal_view_id = EntityId::new();
        initialize_ask_user_question_test(&mut app);
        let executor = app.add_model(|_| AskUserQuestionExecutor::new(terminal_view_id));
        let action = build_action("ask-user-question");

        let execution = executor.update(&mut app, |executor, ctx| {
            let input = ExecuteActionInput {
                action: &action,
                conversation_id: AIConversationId::new(),
            };
            let result: AnyActionExecution = executor.execute(input, ctx).into();
            result
        });

        let AnyActionExecution::Async {
            execute_future,
            on_complete,
        } = execution
        else {
            panic!("expected async execution");
        };

        executor.update(&mut app, |executor, _| {
            executor.cancel();
        });

        let async_result = execute_future.await;
        let result = app.update(|ctx| on_complete(async_result, ctx));
        assert!(matches!(
            result,
            AIAgentActionResultType::AskUserQuestion(AskUserQuestionResult::Cancelled)
        ));
    });
}

#[test]
fn should_autoexecute_uses_active_terminal_permission() {
    App::test((), |mut app| async move {
        let terminal_view_id = EntityId::new();
        let (history, permissions) = initialize_ask_user_question_test(&mut app);
        let executor = app.add_model(|_| AskUserQuestionExecutor::new(terminal_view_id));
        let action = build_action("ask-user-question");
        let conversation_id = history.update(&mut app, |history, ctx| {
            history.start_new_conversation(terminal_view_id, false, false, false, ctx)
        });

        permissions.update(&mut app, |permissions, ctx| {
            permissions.set_ask_user_question_permission(
                AskUserQuestionPermission::Never,
                terminal_view_id,
                ctx,
            );
        });

        let result = executor.update(&mut app, |executor, ctx| {
            let input = ExecuteActionInput {
                action: &action,
                conversation_id,
            };
            executor.should_autoexecute(input, ctx)
        });

        assert!(result);
    });
}
