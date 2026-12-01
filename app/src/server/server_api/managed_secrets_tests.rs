use std::future::Future;
use std::time::Duration;

use futures::executor::block_on;
use mockito::{Matcher, Mock};
use serde_json::json;
use vec1::vec1;
use warp_managed_secrets::client::{IdentityTokenOptions, ManagedSecretsClient as _};
use warp_server_client::base_client::TEAM_UID_HEADER;

use super::super::ServerApi;
use super::IdentityTokenUserFacingError;

#[test]
fn identity_token_user_facing_error_is_distinct_from_transport_errors() {
    let server_api = server_api();
    let message = "Cannot issue a team-scoped identity token: you belong to multiple teams. Select a team using the X-Warp-Team-Uid request header.";
    let mut server = warp_core::channel::ChannelState::mock_server();
    let request = server
        .mock("POST", "/graphql/v2")
        .match_query(Matcher::UrlEncoded(
            "op".to_string(),
            "IssueTaskIdentityToken".to_string(),
        ))
        .match_header(TEAM_UID_HEADER, Matcher::Missing)
        .with_status(200)
        .with_body(
            json!({
                "data": {
                    "issueTaskIdentityToken": {
                        "__typename": "UserFacingError",
                        "error": {"__typename": "InvalidInputError", "message": message},
                        "responseContext": {"serverVersion": null}
                    }
                }
            })
            .to_string(),
        )
        .create();
    drop(server);
    let error = block_on(server_api.issue_task_identity_token(
        IdentityTokenOptions {
            audience: "sts.amazonaws.com".to_string(),
            requested_duration: Duration::from_secs(3600),
            subject_template: vec1!["scoped_principal".to_string()],
        },
    ))
    .unwrap_err();
    assert_eq!(
        error
            .downcast_ref::<IdentityTokenUserFacingError>()
            .unwrap()
            .to_string(),
        message
    );
    request.assert();
}

fn server_api() -> ServerApi {
    let server_api = ServerApi::new_for_test();
    server_api
        .base_client
        .set_ambient_workload_token_for_test("test-workload-token".to_string(), None);
    server_api
}

fn mock_graphql_request(operation: &str, team_uid: Option<&str>) -> Mock {
    let mut server = warp_core::channel::ChannelState::mock_server();
    let request = server
        .mock("POST", "/graphql/v2")
        .match_query(Matcher::UrlEncoded("op".to_string(), operation.to_string()))
        .with_status(200)
        .with_body(r#"{"data":null}"#);
    match team_uid {
        Some(team_uid) => request.match_header(TEAM_UID_HEADER, team_uid).create(),
        None => request
            .match_header(TEAM_UID_HEADER, Matcher::Missing)
            .create(),
    }
}

fn assert_request_sent<T>(request: Mock, future: impl Future<Output = anyhow::Result<T>>) {
    assert!(block_on(future).is_err());
    request.assert();
}

#[test]
fn unscoped_managed_secret_list_omits_team_header() {
    let server_api = server_api();

    assert_request_sent(
        mock_graphql_request("ListManagedSecrets", None),
        server_api.list_secrets(),
    );
}

#[test]
fn unscoped_identity_token_and_task_secret_requests_omit_team_header() {
    let server_api = server_api();

    assert_request_sent(
        mock_graphql_request("TaskSecrets", None),
        server_api.get_task_secrets("task-id".to_string(), "workload-token".to_string()),
    );
    assert_request_sent(
        mock_graphql_request("IssueTaskIdentityToken", None),
        server_api.issue_task_identity_token(
            IdentityTokenOptions {
                audience: "https://example.com".to_string(),
                requested_duration: Duration::from_secs(300),
                subject_template: vec1!["scoped_principal".to_string()],
            },
        ),
    );
}
