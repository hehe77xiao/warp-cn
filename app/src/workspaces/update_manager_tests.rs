use warpui::App;

use super::*;
use crate::settings::PrivacySettings;

#[test]
fn test_set_current_workspace_uid_updates_user_workspaces() {
    App::test((), |mut app| async move {
        app.add_singleton_model(|ctx| UserWorkspaces::mock(vec![], ctx));
        app.add_singleton_model(PrivacySettings::mock);
        app.add_singleton_model(|_| WorkspaceUpdateManager::new(None));

        let uid = app.update(|ctx| {
            UserWorkspaces::handle(ctx).update(ctx, |user_workspaces, ctx| {
                user_workspaces.setup_test_workspace(ctx);
                user_workspaces
                    .current_workspace()
                    .map(|workspace| workspace.uid)
                    .unwrap()
            })
        });

        app.update(|ctx| {
            WorkspaceUpdateManager::handle(ctx).update(ctx, |manager, ctx| {
                manager.set_current_workspace_uid(uid, ctx);
            });
        });

        app.read(|ctx| {
            assert_eq!(
                UserWorkspaces::as_ref(ctx)
                    .current_workspace()
                    .map(|workspace| workspace.uid),
                Some(uid)
            );
        });
    });
}
