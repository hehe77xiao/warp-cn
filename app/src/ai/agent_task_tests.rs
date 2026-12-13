use super::{AgentTaskState, PlatformErrorCode, PlatformErrorMessageFormat};

/// Every local variant must map to the identically-named wire mirror variant;
/// a mismatched arm would silently corrupt task-state and error reporting.
#[test]
fn agent_task_state_maps_to_wire_mirror() {
    let states = [
        AgentTaskState::Blocked,
        AgentTaskState::Cancelled,
        AgentTaskState::Claimed,
        AgentTaskState::Error,
        AgentTaskState::InProgress,
        AgentTaskState::Succeeded,
        AgentTaskState::Failed,
    ];
    for state in states {
        let mirrored: warp_graphql::ai::AgentTaskState = state.into();
        assert_eq!(format!("{:?}", state), format!("{:?}", mirrored));
    }
}

#[test]
fn platform_error_code_maps_to_wire_mirror() {
    let codes = [
        PlatformErrorCode::AgentStreamFailure,
        PlatformErrorCode::AgentStreamNetworkError,
        PlatformErrorCode::AuthenticationRequired,
        PlatformErrorCode::BudgetExceeded,
        PlatformErrorCode::ContentPolicyViolation,
        PlatformErrorCode::EnvironmentSetupFailed,
        PlatformErrorCode::ExternalAuthenticationRequired,
        PlatformErrorCode::FeatureNotAvailable,
        PlatformErrorCode::InsufficientCredits,
        PlatformErrorCode::IntegrationDisabled,
        PlatformErrorCode::IntegrationNotConfigured,
        PlatformErrorCode::InternalError,
        PlatformErrorCode::InvalidRequest,
        PlatformErrorCode::NotAuthorized,
        PlatformErrorCode::ResourceUnavailable,
        PlatformErrorCode::ResourceNotFound,
    ];
    for code in codes {
        let mirrored: warp_graphql::ai::PlatformErrorCode = code.into();
        assert_eq!(format!("{:?}", code), format!("{:?}", mirrored));
    }
}

#[test]
fn platform_error_message_format_maps_to_wire_mirror() {
    let formats = [
        PlatformErrorMessageFormat::PlainText,
        PlatformErrorMessageFormat::SlackMrkdwn,
        PlatformErrorMessageFormat::Markdown,
    ];
    for format in formats {
        let mirrored: warp_graphql::platform_error::PlatformErrorMessageFormat = format.into();
        assert_eq!(format!("{:?}", format), format!("{:?}", mirrored));
    }
}
