use warpui::platform::WindowStyle;
use warpui::{App, UpdateModel};

use super::{AuthOnboardingState, NewWorkspaceSource, RootView};
use crate::GlobalResourceHandles;

#[test]
fn onboarding_slides_skip_content_deep_link_terminal() {
    App::test((), |mut app| async move {
        crate::workspace::view::tests::initialize_app(&mut app);
        let deep_link_global_resource_handles = GlobalResourceHandles::mock(&mut app);
        let (_, deep_link_workspace) = app.add_window(WindowStyle::NotStealFocus, |ctx| {
            crate::workspace::Workspace::new(
                deep_link_global_resource_handles,
                None,
                NewWorkspaceSource::FromCloudConversationId {
                    conversation_id: crate::ai::agent::api::ServerConversationToken::new(
                        "test-deep-link-token".to_string(),
                    ),
                },
                ctx,
            )
        });
        let plain_workspace = crate::workspace::view::tests::mock_workspace(&mut app);

        let global_resource_handles = GlobalResourceHandles::mock(&mut app);
        let (_, root_view) = app.add_window(WindowStyle::NotStealFocus, |ctx| {
            RootView::new(
                global_resource_handles,
                NewWorkspaceSource::Empty {
                    previous_active_window: None,
                    shell: None,
                },
                ctx,
            )
        });

        root_view.update(&mut app, |root_view, ctx| {
            root_view.auth_onboarding_state =
                AuthOnboardingState::Terminal(deep_link_workspace.clone());
            root_view
                .auth_onboarding_state
                .try_open_onboarding_slides(ctx);
        });
        app.read(|ctx| {
            let AuthOnboardingState::Terminal(workspace) =
                &root_view.as_ref(ctx).auth_onboarding_state
            else {
                panic!("a content deep-linked workspace must not be wrapped in onboarding");
            };
            assert_eq!(
                workspace.id(),
                deep_link_workspace.id(),
                "a content deep-linked workspace must not be replaced by onboarding"
            );
        });

        root_view.update(&mut app, |root_view, ctx| {
            root_view.auth_onboarding_state =
                AuthOnboardingState::Terminal(plain_workspace.clone());
            root_view
                .auth_onboarding_state
                .try_open_onboarding_slides(ctx);
        });
        app.read(|ctx| {
            assert!(
                matches!(
                    root_view.as_ref(ctx).auth_onboarding_state,
                    AuthOnboardingState::Onboarding { .. }
                ),
                "a workspace opened with no content deep link should still get onboarding"
            );
        });
    });
}