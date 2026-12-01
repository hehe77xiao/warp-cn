use serde_json::json;

use super::*;

fn output() -> WhoamiOutput {
    WhoamiOutput {
        uid: "user-1".to_string(),
        principal_type: "user",
        display_name: Some("Ada".to_string()),
        email: Some("ada@example.com".to_string()),
        workspace_uid: None,
        workspace_name: None,
    }
}

fn workspace() -> Workspace {
    Workspace::from_local_cache(
        "workspace_uid123456789".to_string().into(),
        "Acme".to_string(),
        None,
    )
}

#[test]
fn workspace_fields_appear_in_json_and_pretty_output() {
    let mut output = output();
    output.set_workspace(Some(&workspace()));

    assert_eq!(
        serde_json::to_value(&output).unwrap(),
        json!({
            "uid": "user-1",
            "type": "user",
            "display_name": "Ada",
            "email": "ada@example.com",
            "workspace_uid": "workspace_uid123456789",
            "workspace_name": "Acme",
        })
    );
    assert_eq!(
        output.pretty(PrincipalType::User),
        "User ID: user-1\nDisplay Name: Ada\nEmail: ada@example.com\nWorkspace UID: workspace_uid123456789\nWorkspace Name: Acme"
    );
}

#[test]
fn missing_workspace_omits_workspace_fields() {
    let mut output = output();
    output.set_workspace(None);

    assert_eq!(
        serde_json::to_value(&output).unwrap(),
        json!({
            "uid": "user-1",
            "type": "user",
            "display_name": "Ada",
            "email": "ada@example.com",
        })
    );
    assert_eq!(
        output.pretty(PrincipalType::User),
        "User ID: user-1\nDisplay Name: Ada\nEmail: ada@example.com"
    );
}
