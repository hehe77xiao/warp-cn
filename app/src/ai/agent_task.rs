//! Agent task state and platform error types, local to the app.
//!
//! Moved out of `warp_graphql` so the agent runtime, blocklist sync and task
//! error classification no longer depend on the wire crate. The GraphQL layer
//! keeps cynic mirror enums for its wire surface; the `From` conversions here
//! bridge local values into wire inputs at the boundary.
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AgentTaskState {
    Blocked,
    Cancelled,
    Claimed,
    Error,
    InProgress,
    Succeeded,
    Failed,
}

/// Machine-readable error code from the platform error catalog.
/// Used in task status messages to identify the class of error.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PlatformErrorCode {
    AgentStreamFailure,
    AgentStreamNetworkError,
    AuthenticationRequired,
    BudgetExceeded,
    ContentPolicyViolation,
    EnvironmentSetupFailed,
    ExternalAuthenticationRequired,
    FeatureNotAvailable,
    InsufficientCredits,
    IntegrationDisabled,
    IntegrationNotConfigured,
    InternalError,
    InvalidRequest,
    NotAuthorized,
    ResourceUnavailable,
    ResourceNotFound,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum PlatformErrorMessageFormat {
    PlainText,
    SlackMrkdwn,
    Markdown,
}

/// Canonical client representation of structured platform-error information.
#[derive(Clone, Debug, PartialEq)]
pub struct PlatformErrorInfo {
    pub error_message: Option<String>,
    pub code: PlatformErrorCode,
    pub http_status: Option<i32>,
    pub user_facing_messages: BTreeMap<PlatformErrorMessageFormat, String>,
    pub detail: Option<String>,
    pub retryable: bool,
    pub is_user_error: Option<bool>,
    pub metadata: BTreeMap<String, String>,
    pub debug: Option<String>,
    pub metrics_category: Option<String>,
    pub trace_id: Option<String>,
}

impl PlatformErrorInfo {
    pub fn new(code: PlatformErrorCode, retryable: bool) -> Self {
        Self {
            error_message: None,
            code,
            http_status: None,
            user_facing_messages: BTreeMap::new(),
            detail: None,
            retryable,
            is_user_error: None,
            metadata: BTreeMap::new(),
            debug: None,
            metrics_category: None,
            trace_id: None,
        }
    }
}

impl From<AgentTaskState> for warp_graphql::ai::AgentTaskState {
    fn from(value: AgentTaskState) -> Self {
        match value {
            AgentTaskState::Blocked => Self::Blocked,
            AgentTaskState::Cancelled => Self::Cancelled,
            AgentTaskState::Claimed => Self::Claimed,
            AgentTaskState::Error => Self::Error,
            AgentTaskState::InProgress => Self::InProgress,
            AgentTaskState::Succeeded => Self::Succeeded,
            AgentTaskState::Failed => Self::Failed,
        }
    }
}

impl From<PlatformErrorCode> for warp_graphql::ai::PlatformErrorCode {
    fn from(value: PlatformErrorCode) -> Self {
        match value {
            PlatformErrorCode::AgentStreamFailure => Self::AgentStreamFailure,
            PlatformErrorCode::AgentStreamNetworkError => Self::AgentStreamNetworkError,
            PlatformErrorCode::AuthenticationRequired => Self::AuthenticationRequired,
            PlatformErrorCode::BudgetExceeded => Self::BudgetExceeded,
            PlatformErrorCode::ContentPolicyViolation => Self::ContentPolicyViolation,
            PlatformErrorCode::EnvironmentSetupFailed => Self::EnvironmentSetupFailed,
            PlatformErrorCode::ExternalAuthenticationRequired => {
                Self::ExternalAuthenticationRequired
            }
            PlatformErrorCode::FeatureNotAvailable => Self::FeatureNotAvailable,
            PlatformErrorCode::InsufficientCredits => Self::InsufficientCredits,
            PlatformErrorCode::IntegrationDisabled => Self::IntegrationDisabled,
            PlatformErrorCode::IntegrationNotConfigured => Self::IntegrationNotConfigured,
            PlatformErrorCode::InternalError => Self::InternalError,
            PlatformErrorCode::InvalidRequest => Self::InvalidRequest,
            PlatformErrorCode::NotAuthorized => Self::NotAuthorized,
            PlatformErrorCode::ResourceUnavailable => Self::ResourceUnavailable,
            PlatformErrorCode::ResourceNotFound => Self::ResourceNotFound,
        }
    }
}

impl From<PlatformErrorMessageFormat> for warp_graphql::platform_error::PlatformErrorMessageFormat {
    fn from(value: PlatformErrorMessageFormat) -> Self {
        match value {
            PlatformErrorMessageFormat::PlainText => Self::PlainText,
            PlatformErrorMessageFormat::SlackMrkdwn => Self::SlackMrkdwn,
            PlatformErrorMessageFormat::Markdown => Self::Markdown,
        }
    }
}

impl From<PlatformErrorInfo> for warp_graphql::platform_error::PlatformErrorInput {
    fn from(info: PlatformErrorInfo) -> Self {
        Self {
            error_message: info.error_message,
            code: info.code.into(),
            http_status: info.http_status,
            user_facing_messages: Some(
                info.user_facing_messages
                    .into_iter()
                    .map(|(format, message)| {
                        warp_graphql::platform_error::PlatformErrorMessageInput {
                            format: format.into(),
                            message,
                        }
                    })
                    .collect(),
            ),
            detail: info.detail,
            retryable: info.retryable,
            is_user_error: info.is_user_error,
            metadata: info
                .metadata
                .into_iter()
                .map(
                    |(key, value)| warp_graphql::platform_error::PlatformErrorMetadataInput {
                        key,
                        value,
                    },
                )
                .collect(),
            debug: info.debug,
            metrics_category: info.metrics_category,
            trace_id: info.trace_id,
        }
    }
}

#[cfg(test)]
#[path = "agent_task_tests.rs"]
mod tests;
