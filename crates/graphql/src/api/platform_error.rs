use crate::ai::PlatformErrorCode;
use crate::schema;

#[derive(cynic::Enum, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum PlatformErrorMessageFormat {
    #[cynic(rename = "PLAIN_TEXT")]
    PlainText,
    #[cynic(rename = "SLACK_MRKDWN")]
    SlackMrkdwn,
    #[cynic(rename = "MARKDOWN")]
    Markdown,
}

#[derive(cynic::QueryFragment, Clone, Debug)]
#[cynic(graphql_type = "PlatformErrorMessage")]
pub struct PlatformErrorMessage {
    pub format: PlatformErrorMessageFormat,
    pub message: String,
}

/// GraphQL output-side representation of [`PlatformErrorInfo`].
#[derive(cynic::QueryFragment, Clone, Debug)]
#[cynic(graphql_type = "PlatformErrorInfo")]
pub struct PlatformErrorInfoResponse {
    pub error_message: String,
    pub code: PlatformErrorCode,
    pub http_status: i32,
    pub user_facing_messages: Vec<PlatformErrorMessage>,
    pub detail: Option<String>,
    pub retryable: bool,
    pub is_user_error: bool,
    pub metadata: Vec<PlatformErrorMetadataResponse>,
    pub debug: Option<String>,
    pub metrics_category: String,
    pub trace_id: Option<String>,
}

#[derive(cynic::QueryFragment, Clone, Debug)]
#[cynic(graphql_type = "PlatformErrorMetadata")]
pub struct PlatformErrorMetadataResponse {
    pub key: String,
    pub value: String,
}

/// GraphQL input-side representation of [`PlatformErrorInfo`].
#[derive(cynic::InputObject, Clone, Debug)]
pub struct PlatformErrorInput {
    #[cynic(skip_serializing_if = "Option::is_none")]
    pub error_message: Option<String>,
    pub code: PlatformErrorCode,
    #[cynic(skip_serializing_if = "Option::is_none")]
    pub http_status: Option<i32>,
    #[cynic(skip_serializing_if = "Option::is_none")]
    pub user_facing_messages: Option<Vec<PlatformErrorMessageInput>>,
    #[cynic(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    pub retryable: bool,
    #[cynic(skip_serializing_if = "Option::is_none")]
    pub is_user_error: Option<bool>,
    pub metadata: Vec<PlatformErrorMetadataInput>,
    #[cynic(skip_serializing_if = "Option::is_none")]
    pub debug: Option<String>,
    #[cynic(skip_serializing_if = "Option::is_none")]
    pub metrics_category: Option<String>,
    #[cynic(skip_serializing_if = "Option::is_none")]
    pub trace_id: Option<String>,
}

#[derive(cynic::InputObject, Clone, Debug)]
pub struct PlatformErrorMessageInput {
    pub format: PlatformErrorMessageFormat,
    pub message: String,
}

#[derive(cynic::InputObject, Clone, Debug)]
pub struct PlatformErrorMetadataInput {
    pub key: String,
    pub value: String,
}
