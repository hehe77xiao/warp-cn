use warpui::elements::Empty;
use warpui::platform::WindowStyle;
use warpui::{AddSingletonModel, App, Element, TypedActionView, View, ViewHandle, WindowId};

use super::*;
use crate::settings::{AISettings, CodeSettings, FocusedTerminalInfo};
use crate::workspaces::workspace::{AdminEnablementSetting, CustomerType, Workspace};

fn initialize_app(app: &mut App, workspaces: Vec<Workspace>) {
    app.add_singleton_model(|ctx| UserWorkspaces::mock(workspaces, ctx));
    app.add_singleton_model(PrivacySettings::mock);
    app.add_singleton_model(CodeSettings::new_with_defaults);
    app.add_singleton_model(AISettings::new_with_defaults);
    app.add_singleton_model(FocusedTerminalInfo::new);
}

#[test]
fn test_codebase_context_enabled_with_no_workspace() {
    App::test((), |mut app| async move {
        initialize_app(&mut app, vec![]);

        app.read(|ctx| {
            let codebase_context_enabled =
                UserWorkspaces::as_ref(ctx).is_codebase_context_enabled(ctx);
            assert!(
                codebase_context_enabled,
                "codebase context should be on by default"
            );
        });
    })
}

fn workspace_for_test() -> Workspace {
    Workspace {
        uid: "workspace_uid123456789".to_string().into(),
        name: "test".to_string(),
        stripe_customer_id: None,
        billing_metadata: Default::default(),
        bonus_grants_purchased_this_month: Default::default(),
        billing_cycle_usage: None,
        has_billing_history: false,
        settings: Default::default(),
        feature_model_choice: Default::default(),
        members: vec![],
        total_requests_used_since_last_refresh: 0,
    }
}

#[test]
fn test_current_workspace_billing_metadata_uses_selected_workspace() {
    let first_workspace = workspace_for_test();
    let mut second_workspace = workspace_for_test();
    second_workspace.uid = "workspace_uid987654321".to_string().into();
    second_workspace.billing_metadata.customer_type = CustomerType::Enterprise;
    let second_workspace_uid = second_workspace.uid;

    App::test((), |mut app| async move {
        initialize_app(&mut app, vec![first_workspace, second_workspace]);

        UserWorkspaces::handle(&app).update(&mut app, |user_workspaces, ctx| {
            user_workspaces.set_current_workspace_uid(second_workspace_uid, ctx);
        });

        app.read(|ctx| {
            assert_eq!(
                UserWorkspaces::as_ref(ctx)
                    .current_workspace_billing_metadata()
                    .map(|metadata| metadata.customer_type),
                Some(CustomerType::Enterprise)
            );
        });
    })
}

#[test]
fn warp_agent_cli_upgrade_link_is_channel_aware_and_user_bound() {
    let user_uid = UserUid::new("user-123");

    assert_eq!(
        UserWorkspaces::warp_agent_cli_upgrade_link(Some(user_uid)),
        format!(
            "{}{STRIPE_SUBSCRIPTION_INTERVAL_PAGE_PREFIX}/user/{user_uid}?source=warp-agent-cli",
            ChannelState::server_root_url(),
        )
    );
}

#[test]
fn warp_agent_cli_upgrade_link_uses_channel_aware_fallback_without_a_user() {
    assert_eq!(
        UserWorkspaces::warp_agent_cli_upgrade_link(None),
        format!(
            "{}{STRIPE_SUBSCRIPTION_INTERVAL_PAGE_PREFIX}?source=warp-agent-cli",
            ChannelState::server_root_url().trim_end_matches('/'),
        )
    );
}

#[derive(Default)]
struct WindowTestView;

impl Entity for WindowTestView {
    type Event = ();
}

impl View for WindowTestView {
    fn ui_name() -> &'static str {
        "WindowTestView"
    }

    fn render(&self, _: &AppContext) -> Box<dyn Element> {
        Empty::new().finish()
    }
}

impl TypedActionView for WindowTestView {
    type Action = ();
}

fn create_test_window(app: &mut App) -> (WindowId, ViewHandle<WindowTestView>) {
    app.add_window(WindowStyle::NotStealFocus, |_| WindowTestView)
}

#[test]
fn test_codebase_context_uses_workspace_setting() {
    let mut workspace = workspace_for_test();
    workspace.settings.codebase_context_settings.setting = AdminEnablementSetting::Disable;

    App::test((), |mut app| async move {
        initialize_app(&mut app, vec![workspace]);

        app.read(|ctx| {
            let user_workspaces = UserWorkspaces::as_ref(ctx);
            assert!(!user_workspaces.is_codebase_context_enabled(ctx));
        });
    })
}

#[test]
fn test_default_host_slug_reads_workspace_settings() {
    let mut workspace = workspace_for_test();
    workspace.settings.default_host_slug = Some("workspace-host".to_string());

    App::test((), |mut app| async move {
        initialize_app(&mut app, vec![workspace]);

        let (window_id, _view) = create_test_window(&mut app);
        UserWorkspaces::handle(&app).update(&mut app, |user_workspaces, ctx| {
            user_workspaces.register_window(window_id, ctx);
        });

        app.read(|ctx| {
            let user_workspaces = UserWorkspaces::as_ref(ctx);
            assert_eq!(
                user_workspaces.default_host_slug(),
                Some("workspace-host"),
                "the workspace's own default host is used"
            );
        });
    })
}
