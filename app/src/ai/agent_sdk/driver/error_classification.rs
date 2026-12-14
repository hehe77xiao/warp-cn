use super::AgentDriverError;
use crate::ai::agent::RenderableAIError;
use crate::ai::agent_task::{
    AgentTaskState, PlatformErrorCode, PlatformErrorInfo, PlatformErrorMessageFormat,
};
use crate::server::server_api::ai::TaskStatusUpdate;

/// Classify an `AgentDriverError` into a task state and a `TaskStatusUpdate`
/// describing the failure.
pub fn classify_driver_error(error: &AgentDriverError) -> (AgentTaskState, TaskStatusUpdate) {
    match error {
        // --- Warp-side errors (task → ERROR) ---
        AgentDriverError::TerminalUnavailable | AgentDriverError::InvalidRuntimeState => (
            AgentTaskState::Error,
            TaskStatusUpdate::with_error_code(
                "An internal error occurred. Please try running your task again. If the issue persists, contact support.",
                PlatformErrorCode::InternalError,
            ),
        ),
        AgentDriverError::BootstrapFailed { error } => (
            AgentTaskState::Error,
            TaskStatusUpdate::with_error_code(
                format!("Terminal session failed to start: {error}"),
                PlatformErrorCode::InternalError,
            ),
        ),
        AgentDriverError::WarpDriveSyncFailed => (
            AgentTaskState::Error,
            TaskStatusUpdate::with_error_code(
                "Warp Drive failed to sync. Please check your network connection and try again.",
                PlatformErrorCode::InternalError,
            ),
        ),
        AgentDriverError::NotLoggedIn => {
            let bin = warp_cli::binary_name().unwrap_or_else(|| "warp".to_string());
            (
                AgentTaskState::Error,
                TaskStatusUpdate::with_error_code(
                    format!(
                        "Authentication required. Log in via '{bin} login', provide an API key via '--api-key', or set the WARP_API_KEY environment variable."
                    ),
                    PlatformErrorCode::AuthenticationRequired,
                ),
            )
        }

        // --- User-side errors (task → FAILED) ---
        AgentDriverError::MCPServerNotFound(uuid) => (
            AgentTaskState::Failed,
            TaskStatusUpdate::with_error_code(
                format!(
                    "MCP server {uuid} was not found. Verify the server exists in your Warp Drive and the UUID is correct."
                ),
                PlatformErrorCode::EnvironmentSetupFailed,
            ),
        ),
        AgentDriverError::ManagedMcpResolutionFailed { uid, message } => (
            AgentTaskState::Failed,
            TaskStatusUpdate::with_error_code(
                format!("Managed MCP server {uid} could not be resolved: {message}"),
                PlatformErrorCode::EnvironmentSetupFailed,
            ),
        ),
        AgentDriverError::MCPStartupFailed { details } => {
            let server_lines = details
                .iter()
                .map(|detail| format!("- {detail}"))
                .collect::<Vec<_>>()
                .join("\n");
            (
                AgentTaskState::Failed,
                TaskStatusUpdate::with_error_code(
                    format!(
                        "One or more MCP servers failed to start:\n\n{server_lines}\n\nCheck that each server's configuration is valid and that it is reachable from the agent's environment."
                    ),
                    PlatformErrorCode::EnvironmentSetupFailed,
                ),
            )
        }
        AgentDriverError::MCPJsonParseError(msg) => (
            AgentTaskState::Failed,
            TaskStatusUpdate::with_error_code(
                format!("Failed to parse MCP server JSON configuration: {msg}"),
                PlatformErrorCode::EnvironmentSetupFailed,
            ),
        ),
        AgentDriverError::MCPMissingVariables => (
            AgentTaskState::Failed,
            TaskStatusUpdate::with_error_code(
                "MCP server configuration is missing required variables. Provide all required environment variables or template values.",
                PlatformErrorCode::EnvironmentSetupFailed,
            ),
        ),
        AgentDriverError::AIWorkflowNotFound(id) => (
            AgentTaskState::Failed,
            TaskStatusUpdate::with_error_code(
                format!(
                    "Saved prompt not found for ID {id}. Verify the prompt exists in your Warp Drive."
                ),
                PlatformErrorCode::ResourceNotFound,
            ),
        ),
        AgentDriverError::EnvironmentNotFound(id) => (
            AgentTaskState::Failed,
            TaskStatusUpdate::with_error_code(
                format!(
                    "Environment '{id}' not found. Verify the environment ID and ensure it exists in your team settings."
                ),
                PlatformErrorCode::ResourceNotFound,
            ),
        ),
        AgentDriverError::EnvironmentSetupFailed(msg) => (
            AgentTaskState::Failed,
            TaskStatusUpdate::with_error_code(
                format!(
                    "Environment setup failed: {msg}. Check your repository URLs and setup commands."
                ),
                PlatformErrorCode::EnvironmentSetupFailed,
            ),
        ),
        AgentDriverError::SetupCommandFailed {
            command, output, ..
        } => (
            AgentTaskState::Failed,
            setup_command_status_update(error, command, output.as_deref()),
        ),
        AgentDriverError::SetupCommandTimedOut { .. } => (
            AgentTaskState::Failed,
            TaskStatusUpdate::with_error_code(
                error.to_string(),
                PlatformErrorCode::EnvironmentSetupFailed,
            ),
        ),
        // The shell died while an environment setup command was running
        // (e.g. the command ran `exit`). This is a user-side environment
        // configuration problem, so classify as FAILED.
        AgentDriverError::SetupCommandExitedShell { .. } => (
            AgentTaskState::Failed,
            TaskStatusUpdate::with_error_code(
                error.to_string(),
                PlatformErrorCode::EnvironmentSetupFailed,
            ),
        ),
        AgentDriverError::InvalidWorkingDirectory { path, .. } => (
            AgentTaskState::Failed,
            TaskStatusUpdate::with_error_code(
                format!(
                    "Working directory '{}' does not exist or is not a directory. Verify the path in your environment configuration.",
                    path.display()
                ),
                PlatformErrorCode::EnvironmentSetupFailed,
            ),
        ),

        // --- Conversation errors ---
        // Delegate to classify_renderable_error for the ERROR vs FAILED distinction.
        AgentDriverError::ConversationError { error } => {
            let (state, update) = classify_renderable_error(error);
            (
                state,
                update.unwrap_or_else(|| {
                    TaskStatusUpdate::with_error_code(
                        error.to_string(),
                        PlatformErrorCode::InternalError,
                    )
                }),
            )
        }

        // --- Cancellation / Blocked (no error code) ---
        AgentDriverError::ConversationCancelled { .. } => (
            AgentTaskState::Cancelled,
            TaskStatusUpdate::message("Task cancelled."),
        ),
        AgentDriverError::ConversationBlocked { blocked_action } => (
            AgentTaskState::Blocked,
            TaskStatusUpdate::message(format!(
                "The agent got stuck waiting for user confirmation on the action: {blocked_action}"
            )),
        ),

        // --- Setup errors ---
        AgentDriverError::TeamMetadataRefreshFailed(err) => (
            AgentTaskState::Error,
            TaskStatusUpdate::with_error_code(
                format!("Failed to refresh team metadata: {err:#}"),
                PlatformErrorCode::InternalError,
            ),
        ),
        AgentDriverError::SkillResolutionFailed(msg) => (
            AgentTaskState::Failed,
            TaskStatusUpdate::with_error_code(
                format!("Skill resolution failed: {msg}"),
                PlatformErrorCode::ResourceNotFound,
            ),
        ),
        AgentDriverError::ConfigBuildFailed(err) => (
            AgentTaskState::Failed,
            TaskStatusUpdate::with_error_code(
                format!("Failed to build agent configuration: {err}"),
                PlatformErrorCode::EnvironmentSetupFailed,
            ),
        ),
        AgentDriverError::PromptResolutionFailed(err) => (
            AgentTaskState::Error,
            TaskStatusUpdate::with_error_code(
                format!("Failed to resolve prompt for the run: {err}"),
                PlatformErrorCode::InternalError,
            ),
        ),
        AgentDriverError::TaskMetadataFetchFailed(err) => (
            AgentTaskState::Error,
            TaskStatusUpdate::with_error_code(
                format!("Failed to fetch task metadata: {err}"),
                PlatformErrorCode::InternalError,
            ),
        ),
        AgentDriverError::ConversationLoadFailed(msg) => (
            AgentTaskState::Error,
            TaskStatusUpdate::with_error_code(
                format!("Failed to load conversation: {msg}"),
                PlatformErrorCode::InternalError,
            ),
        ),
        AgentDriverError::ConversationHarnessMismatch {
            conversation_id,
            expected,
            got,
        } => (
            AgentTaskState::Failed,
            TaskStatusUpdate::with_error_code(
                format!(
                    "Conversation {conversation_id} was produced by the {expected} harness, but --harness {got} was requested. \
                     Re-run with --harness {expected} (or omit --harness) to continue this conversation."
                ),
                PlatformErrorCode::EnvironmentSetupFailed,
            ),
        ),
        AgentDriverError::TaskHarnessMismatch {
            task_id,
            expected,
            got,
        } => (
            AgentTaskState::Failed,
            TaskStatusUpdate::with_error_code(
                format!(
                    "Task {task_id} was created with the {expected} harness, but --harness {got} was requested. \
                     Re-run with --harness {expected} (or omit --harness) to continue this task."
                ),
                PlatformErrorCode::EnvironmentSetupFailed,
            ),
        ),
        AgentDriverError::HarnessCommandFailed { exit_code, output } => {
            let mut platform_error =
                PlatformErrorInfo::new(PlatformErrorCode::InternalError, false);
            platform_error.detail.clone_from(output);
            (
                AgentTaskState::Failed,
                TaskStatusUpdate {
                    message: format!("Harness command exited with code {exit_code}"),
                    error_code: Some(PlatformErrorCode::InternalError),
                    platform_error: Some(Box::new(platform_error)),
                },
            )
        }
        AgentDriverError::HarnessSetupFailed { harness, reason } => (
            AgentTaskState::Failed,
            TaskStatusUpdate::with_error_code(
                format!("Harness '{harness}' validation failed: {reason}"),
                PlatformErrorCode::EnvironmentSetupFailed,
            ),
        ),
        AgentDriverError::HarnessConfigSetupFailed { harness, error } => (
            AgentTaskState::Failed,
            TaskStatusUpdate::with_error_code(
                format!("Harness '{harness}' config setup failed: {error}"),
                PlatformErrorCode::EnvironmentSetupFailed,
            ),
        ),
        AgentDriverError::HarnessAuthCheckFailed { harness, .. } => {
            let message = format!(
                "Harness '{harness}' authentication check failed: login credentials \
                 are invalid or expired. Verify that the authentication secret \
                 configured for this harness is correct."
            );
            (
                AgentTaskState::Failed,
                TaskStatusUpdate::with_error_code(
                    message,
                    PlatformErrorCode::AuthenticationRequired,
                ),
            )
        }
        AgentDriverError::HarnessRuntimeFailureDetected {
            harness,
            pattern,
            excerpt,
        } => {
            let message = format!(
                "Harness '{harness}' could not make a successful API request. \
                 Matched failure pattern '{pattern}' in harness output: \"{excerpt}\". \
                 This usually means the API key is invalid, out of credits, or the \
                 account is misconfigured."
            );
            (
                AgentTaskState::Failed,
                TaskStatusUpdate::with_error_code(
                    message,
                    PlatformErrorCode::AuthenticationRequired,
                ),
            )
        }

        // The harness didn't respond to any graceful exit attempt and had to
        // be forcibly killed. This is a Warp/CLI interaction gap rather than
        // something the user misconfigured, but the run's own outcome was
        // already decided before shutdown, so classify like other harness
        // command-failure variants (FAILED) rather than an internal ERROR.
        AgentDriverError::HarnessExitTimedOut { harness } => (
            AgentTaskState::Failed,
            TaskStatusUpdate::with_error_code(
                format!("Harness '{harness}' did not exit gracefully and was forcibly terminated."),
                PlatformErrorCode::InternalError,
            ),
        ),

        // The sandbox deadline is either a fixed limit (free plan) the user can
        // remove by upgrading, or a configurable limit (paid plan) they can adjust.
        // Either way, it's a task outcome: the user's work didn't fit in the allowed
        // time, so report as FAILED with no error code.
        AgentDriverError::SandboxDeadlineReached { .. } => (
            AgentTaskState::Failed,
            TaskStatusUpdate::message(error.to_string()),
        ),
    }
}

pub(super) fn setup_command_status_update(
    error: &AgentDriverError,
    command: &str,
    output: Option<&str>,
) -> TaskStatusUpdate {
    let plain_text = format!("{error}. Check your repository URLs and setup commands.");
    let mut update = TaskStatusUpdate::with_error_code(
        plain_text.clone(),
        PlatformErrorCode::EnvironmentSetupFailed,
    );

    if let Some(output) = output {
        // Indentation keeps arbitrary backticks in the output from closing a fenced code block.
        let markdown = format!(
            "Failed to run setup command {}:\n\n    {}\n\nCheck your repository URLs and setup commands.",
            markdown_code_span(command),
            output.replace('\n', "\n    "),
        );
        let info = update.platform_error.as_mut().expect("platform error");
        info.user_facing_messages
            .insert(PlatformErrorMessageFormat::PlainText, plain_text);
        info.user_facing_messages
            .insert(PlatformErrorMessageFormat::Markdown, markdown);
    }
    update
}

fn markdown_code_span(text: &str) -> String {
    let longest_run = text
        .split(|character| character != '`')
        .map(str::len)
        .max()
        .unwrap_or(0);
    let fence = "`".repeat(longest_run + 1);
    let text = text.replace("\r\n", " ").replace(&['\r', '\n'][..], " ");
    let padding = if text.starts_with('`') || text.ends_with('`') {
        " "
    } else {
        ""
    };
    format!("{fence}{padding}{text}{padding}{fence}")
}

pub(crate) fn classify_renderable_error(
    error: &RenderableAIError,
) -> (AgentTaskState, Option<TaskStatusUpdate>) {
    match error {
        RenderableAIError::QuotaLimit {
            user_display_message,
        } => (
            AgentTaskState::Failed,
            Some(TaskStatusUpdate::with_error_code(
                user_display_message.as_deref().unwrap_or(
                    "Your team has run out of credits. Purchase more credits to continue.",
                ),
                PlatformErrorCode::InsufficientCredits,
            )),
        ),
        RenderableAIError::ServerOverloaded => (
            AgentTaskState::Error,
            Some(TaskStatusUpdate::with_error_code(
                "Warp is temporarily overloaded. Please try again shortly.",
                PlatformErrorCode::ResourceUnavailable,
            )),
        ),
        RenderableAIError::InternalWarpError => (
            AgentTaskState::Error,
            Some(TaskStatusUpdate::with_error_code(
                "An internal error occurred during the conversation. Please try again.",
                PlatformErrorCode::InternalError,
            )),
        ),
        RenderableAIError::ContextWindowExceeded(msg) => (
            AgentTaskState::Failed,
            Some(TaskStatusUpdate::with_error_code(
                format!("Context window exceeded: {msg}"),
                PlatformErrorCode::InternalError,
            )),
        ),
        RenderableAIError::InvalidApiKey { provider, .. } => (
            AgentTaskState::Failed,
            Some(TaskStatusUpdate::with_error_code(
                format!("Invalid API key for {provider}. Update your API key in settings."),
                PlatformErrorCode::AuthenticationRequired,
            )),
        ),
        RenderableAIError::TransientNetworkError { .. } => (
            AgentTaskState::Error,
            Some(TaskStatusUpdate::with_error_code(
                error.to_string(),
                PlatformErrorCode::AgentStreamNetworkError,
            )),
        ),
        RenderableAIError::AgentStreamFailure { error_message } => (
            AgentTaskState::Error,
            Some(TaskStatusUpdate::with_error_code(
                error_message,
                PlatformErrorCode::AgentStreamFailure,
            )),
        ),
        RenderableAIError::Other {
            error_message,
            is_user_error,
            ..
        } => {
            if *is_user_error {
                (
                    AgentTaskState::Failed,
                    Some(TaskStatusUpdate::with_error_code(
                        error_message,
                        PlatformErrorCode::InvalidRequest,
                    )),
                )
            } else {
                (
                    AgentTaskState::Error,
                    Some(TaskStatusUpdate::with_error_code(
                        error_message,
                        PlatformErrorCode::InternalError,
                    )),
                )
            }
        }
        RenderableAIError::AgentExitedShell { .. } | RenderableAIError::TerminalSessionLost => (
            AgentTaskState::Failed,
            Some(TaskStatusUpdate::with_error_code(
                error.to_string(),
                PlatformErrorCode::InvalidRequest,
            )),
        ),
        RenderableAIError::CloudStartupFailed(msg) => (
            AgentTaskState::Error,
            Some(TaskStatusUpdate::with_error_code(
                msg,
                PlatformErrorCode::InternalError,
            )),
        ),
        RenderableAIError::ChatGPTSubscriptionError { .. } => (
            AgentTaskState::Failed,
            Some(TaskStatusUpdate::with_error_code(
                error.to_string(),
                PlatformErrorCode::InvalidRequest,
            )),
        ),
    }
}

#[cfg(test)]
#[path = "error_classification_tests.rs"]
mod tests;
