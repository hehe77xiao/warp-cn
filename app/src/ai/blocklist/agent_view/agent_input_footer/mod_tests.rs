use std::collections::HashMap;

use persistence::model::PRIMARY_AGENT_CATEGORY;
use warp_multi_agent_api as api;
use warpui::{App, SingletonEntity};

use super::*;
use crate::ai::blocklist::{InputConfig, InputType};
use crate::terminal::cli_agent_sessions::{
    CLIAgentInputEntrypoint, CLIAgentInputState, CLIAgentSession, CLIAgentSessionContext,
    CLIAgentSessionStatus, CLIAgentSessionsModel,
};
use crate::test_util::add_window_with_terminal;
use crate::test_util::terminal::initialize_app_for_terminal_view;

fn claude_session() -> CLIAgentSession {
    CLIAgentSession {
        agent: CLIAgent::Claude,
        status: CLIAgentSessionStatus::InProgress,
        session_context: CLIAgentSessionContext::default(),
        input_state: CLIAgentInputState::Open {
            entrypoint: CLIAgentInputEntrypoint::FooterButton,
            previous_input_config: InputConfig {
                input_type: InputType::AI,
                is_locked: true,
            },
            previous_was_lock_set_with_empty_buffer: true,
        },
        listener: None,
        plugin_version: None,
        remote_host: None,
        draft_text: None,
        custom_command_prefix: None,
        received_rich_notification: false,
        should_auto_toggle_input: false,
    }
}

fn start_cli_session(
    view: &mut crate::terminal::TerminalView,
    ctx: &mut ViewContext<crate::terminal::TerminalView>,
) {
    let view_id = view.id();
    CLIAgentSessionsModel::handle(ctx).update(ctx, |sessions, ctx| {
        sessions.set_session(view_id, claude_session(), ctx);
    });
}

fn rendered_cli_footer_child_ids(
    view: &crate::terminal::TerminalView,
    ctx: &AppContext,
) -> Vec<EntityId> {
    let footer = view.input().as_ref(ctx).agent_input_footer().as_ref(ctx);
    assert!(
        footer.is_cli_agent_session_active(ctx),
        "CLI session must be active so render uses the CLI footer",
    );
    footer.render(ctx).debug_child_view_ids()
}

fn charged_usage_metadata()
-> warp_multi_agent_api::response_event::stream_finished::ConversationUsageMetadata {
    use warp_multi_agent_api::response_event::stream_finished;

    stream_finished::ConversationUsageMetadata {
        credits_spent: 4.5,
        total_charges: Some(api::RequestCharges {
            usage_by_category: HashMap::from([(
                PRIMARY_AGENT_CATEGORY.to_string(),
                api::ChargedUsage {
                    direct_api_inference_usage: HashMap::from([(
                        "gpt-5.5".to_string(),
                        api::InferenceUsage {
                            token_count: Some(api::TokenCount {
                                input: 1000,
                                ..Default::default()
                            }),
                            token_cost: Some(api::TokenCost {
                                input_cost_in_cents: 45.0,
                                input_cost_in_credits: 4.5,
                                ..Default::default()
                            }),
                            ..Default::default()
                        },
                    )]),
                    ..Default::default()
                },
            )]),
        }),
        ..Default::default()
    }
}

#[test]
fn cli_footer_omits_cloud_indicator_for_local_cli_session() {
    App::test((), |mut app| async move {
        initialize_app_for_terminal_view(&mut app);
        let terminal = add_window_with_terminal(&mut app, None);

        terminal.update(&mut app, |view, ctx| {
            start_cli_session(view, ctx);
            let footer = view.input().as_ref(ctx).agent_input_footer().as_ref(ctx);
            let live_id = footer.live_session_indicator_id();
            let new_vm_id = footer.new_cloud_vm_indicator_id();
            let child_ids = rendered_cli_footer_child_ids(view, ctx);
            assert!(
                !child_ids.contains(&live_id) && !child_ids.contains(&new_vm_id),
                "local CLI footer should omit both cloud indicators, got {child_ids:?}"
            );
        });
    });
}
