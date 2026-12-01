use super::*;

#[test]
fn test_workspace_admin_panel_link_generation() {
    let expected_link = format!("{}/admin", ChannelState::server_root_url());
    let actual_link = AdminActions::admin_panel_link_for_workspace();
    assert_eq!(actual_link, expected_link);
}
