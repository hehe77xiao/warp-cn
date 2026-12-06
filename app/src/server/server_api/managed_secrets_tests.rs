use std::future::Future;

use futures::executor::block_on;
use mockito::{Matcher, Mock};
use warp_managed_secrets::client::ManagedSecretsClient as _;
use warp_server_client::base_client::TEAM_UID_HEADER;

use super::super::ServerApi;

fn server_api() -> ServerApi {
    let server_api = ServerApi::new_for_test();
    server_api
        .base_client
        .set_ambient_workload_token_for_test("test-workload-token".to_string(), None);
    server_api
}

fn mock_graphql_request(operation: &str) -> Mock {
    let mut server = warp_core::channel::ChannelState::mock_server();
    server
        .mock("POST", "/graphql/v2")
        .match_query(Matcher::UrlEncoded("op".to_string(), operation.to_string()))
        .with_status(200)
        .with_body(r#"{"data":null}"#)
        .match_header(TEAM_UID_HEADER, Matcher::Missing)
        .create()
}

fn assert_request_sent<T>(request: Mock, future: impl Future<Output = anyhow::Result<T>>) {
    assert!(block_on(future).is_err());
    request.assert();
}

#[test]
fn unscoped_managed_secret_list_omits_team_header() {
    let server_api = server_api();

    assert_request_sent(
        mock_graphql_request("ListManagedSecrets"),
        server_api.list_secrets(),
    );
}

#[test]
fn unscoped_task_secret_request_omits_team_header() {
    let server_api = server_api();

    assert_request_sent(
        mock_graphql_request("TaskSecrets"),
        server_api.get_task_secrets("task-id".to_string(), "workload-token".to_string()),
    );
}
