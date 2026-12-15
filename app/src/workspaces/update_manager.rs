use std::sync::mpsc::SyncSender;

use anyhow::Context;
use warp_errors::report_if_error;
use warpui::{Entity, ModelContext, SingletonEntity};

use super::user_workspaces::UserWorkspaces;
use super::workspace::WorkspaceUid;
use crate::persistence::ModelEvent;

/// WorkspaceUpdateManager persists workspace-selection state to the local
/// database. The cloud workspace-metadata polling and refresh paths that used
/// to live here are gone; workspace contents come from the local cache.
pub struct WorkspaceUpdateManager {
    model_event_sender: Option<SyncSender<ModelEvent>>,
}

impl WorkspaceUpdateManager {
    pub fn new(model_event_sender: Option<SyncSender<ModelEvent>>) -> Self {
        Self { model_event_sender }
    }

    #[cfg(any(test, all(feature = "tui", feature = "test-util")))]
    pub fn mock() -> Self {
        Self::new(Default::default())
    }

    fn save_to_db(&self, events: impl IntoIterator<Item = ModelEvent>) {
        let model_event_sender = self.model_event_sender.clone();
        if let Some(model_event_sender) = &model_event_sender {
            for event in events {
                report_if_error!(
                    model_event_sender
                        .send(event)
                        .context("Unable to save teams metadata to sqlite")
                );
            }
        }
    }

    pub fn set_current_workspace_uid(
        &mut self,
        workspace_uid: WorkspaceUid,
        ctx: &mut ModelContext<Self>,
    ) {
        UserWorkspaces::handle(ctx).update(ctx, |user_workspaces, ctx| {
            user_workspaces.set_current_workspace_uid(workspace_uid, ctx);
        });

        // Update sqlite
        self.save_to_db([ModelEvent::SetCurrentWorkspace { workspace_uid }]);
    }
}

impl Entity for WorkspaceUpdateManager {
    type Event = ();
}

impl SingletonEntity for WorkspaceUpdateManager {}

#[cfg(test)]
#[path = "update_manager_tests.rs"]
mod tests;
