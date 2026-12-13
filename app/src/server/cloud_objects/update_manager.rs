use std::collections::HashSet;
use std::future::Future;
use std::sync::Arc;
use std::sync::mpsc::SyncSender;
use std::time::Duration;

use chrono::{DateTime, Utc};
use cloud_object_models::{CloudFolderModel, Workflow};
use lazy_static::lazy_static;
use regex::Regex;
use warp_errors::report_error;
use warp_graphql::mcp_gallery_template::MCPGalleryTemplate;
use warp_graphql::object_permissions::AccessLevel;
use warp_graphql::scalars::time::ServerTimestamp;
use warpui::r#async::FutureId;
use warpui::{AppContext, Entity, ModelContext, RequestState, RetryOption, SingletonEntity};

use crate::ai::agent::conversation::AIConversationId;
use crate::ai::ambient_agents::AmbientAgentTaskId;
use crate::ai::blocklist::BlocklistAIHistoryModel;
use crate::ai::cloud_environments::{AmbientAgentEnvironment, CloudAmbientAgentEnvironmentModel};
use crate::ai::execution_profiles::{AIExecutionProfile, CloudAIExecutionProfileModel};
use crate::ai::facts::{AIFact, CloudAIFactModel};
#[cfg(not(target_family = "wasm"))]
use crate::ai::mcp::templatable::{CloudTemplatableMCPServerModel, TemplatableMCPServer};
use crate::auth::AuthStateProvider;
use crate::cloud_object::model::actions::{
    ObjectAction, ObjectActionHistory, ObjectActionType, ObjectActions,
};
use crate::cloud_object::model::generic_string_model::{
    GenericStringModel, GenericStringObjectId, Serializer, StringModel,
};
use crate::cloud_object::model::persistence::{CloudModel, CloudModelEvent, UpdateSource};
use crate::cloud_object::model::view::{CloudViewModel, Editor, EditorState};
use crate::cloud_object::model::workflow_enum::{CloudWorkflowEnumModel, WorkflowEnum};
use crate::cloud_object::sharing::SharingAccessLevel;
use crate::cloud_object::{
    CloudLinkSharing, CloudModelType, CloudObject, CloudObjectEventEntrypoint,
    CloudObjectTypeAndId, CloudWorkflowModel, GenericCloudObject, GenericStringObjectFormat,
    JsonObjectType, ObjectDeleteResult, ObjectIdType, ObjectMetadataUpdateResult,
    ObjectPermissionsUpdateData, Owner, Revision, ServerMetadata, ServerPermissions, Space,
    WorkflowId,
};
use crate::notebooks::{CloudNotebookModel, NotebookId};
use crate::persistence::ModelEvent;
use crate::server::ids::{ClientId, HashableId, ObjectUid, ServerId, SyncId, ToServerId};
use crate::server::server_api::object::{GuestIdentifier, ObjectClient};
use crate::workspaces::user_profiles::UserProfiles;
use crate::workspaces::user_workspaces::UserWorkspaces;

lazy_static! {
    /// For online-only operations, we want to quickly determine if the operation can succeed,
    /// so that if it can't, we can put the user back into the known good state.
    /// So we try 3 times to prevent any transient failures.
    static ref ONLINE_ONLY_OPERATION_RETRY_STRATEGY: RetryOption =
        RetryOption::exponential(Duration::from_millis(500) /* interval */, 2. /* exponential factor */, 3 /* max retry count */);

    static ref DUPLICATE_OBJECT_NAME_REGEX: Regex = Regex::new(r" \((\d+)\)$").expect("regex should not fail to compile");

}

#[derive(Debug, PartialEq)]
pub enum OperationSuccessType {
    Success,
    Failure,
    Rejection,
    Denied(String),
    FeatureNotAvailable,
}

#[derive(Debug, PartialEq)]
pub enum ObjectOperation {
    Create { initiated_by: InitiatedBy },
    Update,
    MoveToFolder,
    MoveToDrive,
    Trash,
    TakeEditAccess,
    Untrash,
    Delete { initiated_by: InitiatedBy },
    EmptyTrash,
    UpdatePermissions,
    Leave,
}

#[derive(Debug)]
pub struct ObjectOperationResult {
    pub success_type: OperationSuccessType,
    pub operation: ObjectOperation,
    pub client_id: Option<ClientId>,
    pub server_id: Option<ServerId>,
    pub num_objects: Option<i32>, // counts number of objects (including descendants) deleted for permadeletion
}

#[derive(Debug)]
pub enum UpdateManagerEvent {
    ObjectOperationComplete {
        result: ObjectOperationResult,
    },
    MCPGalleryUpdated {
        templates: Vec<MCPGalleryTemplate>,
    },
    AmbientTaskUpdated {
        task_id: AmbientAgentTaskId,
        timestamp: DateTime<Utc>,
    },
}

/// An enum that defines whether the action was initiated by the user or the system.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InitiatedBy {
    User,
    System,
}

#[derive(Debug)]
pub struct GenericStringObjectInput<T, S>
where
    T: StringModel<
            CloudObjectType = GenericCloudObject<GenericStringObjectId, GenericStringModel<T, S>>,
        > + 'static,
    S: Serializer<T> + 'static,
{
    pub id: ClientId,
    pub model: GenericStringModel<T, S>,
    pub initial_folder_id: Option<SyncId>,
    pub entrypoint: CloudObjectEventEntrypoint,
}

/// The UpdateManager is responsible for delegating work when there is a
/// local update to an object (e.g. via a user interaction). Specifically, it
/// will write to SQLite and interact with the CloudModel to update the
/// in-memory state used by the object views.
pub struct UpdateManager {
    model_event_sender: Option<SyncSender<ModelEvent>>,
    object_client: Arc<dyn ObjectClient>,
    spawned_futures: Vec<FutureId>,
}

impl UpdateManager {
    pub fn new(
        model_event_sender: Option<SyncSender<ModelEvent>>,
        object_client: Arc<dyn ObjectClient>,
    ) -> Self {
        Self {
            model_event_sender,
            object_client,
            spawned_futures: Default::default(),
        }
    }

    #[cfg(test)]
    pub fn mock() -> Self {
        use crate::server::server_api::ServerApiProvider;

        Self::new(
            None,
            ServerApiProvider::new_for_test().get_cloud_objects_client(),
        )
    }

    #[cfg(any(test, feature = "integration_tests"))]
    pub fn spawned_futures(&self) -> &[FutureId] {
        &self.spawned_futures
    }

    fn save_to_db(&self, events: impl IntoIterator<Item = ModelEvent>) {
        let model_event_sender = self.model_event_sender.clone();
        if let Some(model_event_sender) = &model_event_sender {
            for event in events {
                if let Err(e) = model_event_sender.send(event) {
                    report_error!(anyhow::Error::new(e).context("Error saving to database"));
                }
            }
        }
    }

    /// Completes immediately: the local-only build loads cloud-object models from
    /// SQLite synchronously at startup, so there is no server-side initial load
    /// to wait for.
    pub fn initial_load_complete(&self) -> impl Future<Output = ()> + use<> {
        std::future::ready(())
    }

    /// Always `true` — see [`Self::initial_load_complete`].
    pub(crate) fn has_completed_initial_load(&self) -> bool {
        true
    }

    fn save_in_memory_object_to_sqlite(&mut self, cloud_model: &CloudModel, uid: &ObjectUid) {
        if let Some(cloud_object) = cloud_model.get_by_uid(uid) {
            self.save_to_db([cloud_object.upsert_event()]);
        }
    }

    fn save_in_memory_object_metadata_to_sqlite(
        &mut self,
        cloud_model: &CloudModel,
        uid: &ObjectUid,
        hashed_sqlite_id: &str,
    ) {
        if let Some(cloud_object) = cloud_model.get_by_uid(uid) {
            let metadata = cloud_object.metadata().clone();
            let event = ModelEvent::UpdateObjectMetadata {
                id: hashed_sqlite_id.to_string(),
                metadata,
            };
            self.save_to_db([event]);
        }
    }

    /// Save the results of a permissions update (from APIs that use [`ObjectPermissionsUpdateData`]) in-memory and
    /// to SQLite.
    ///
    /// This will overwrite the pending permissions change flag, so should *only* be called with
    /// API responses.
    fn save_permissions_update(
        &self,
        uid: &ObjectUid,
        update: ObjectPermissionsUpdateData,
        ctx: &mut ModelContext<Self>,
    ) {
        // Store the updated permissions in-memory.
        let permissions_upsert = CloudModel::handle(ctx).update(ctx, |cloud_model, ctx| {
            cloud_model.update_object_permissions(
                uid,
                update.permissions,
                UpdateSource::Local,
                ctx,
            );
            cloud_model
                .get_by_uid(uid)
                .map(|object| object.upsert_event())
        });

        // Store any new user profiles in memory.
        UserProfiles::handle(ctx).update(ctx, |user_profiles, _| {
            user_profiles.insert_profiles(&update.profiles);
        });

        let profile_upsert = if update.profiles.is_empty() {
            None
        } else {
            Some(ModelEvent::UpsertUserProfiles {
                profiles: update.profiles,
            })
        };

        let events = permissions_upsert.into_iter().chain(profile_upsert);
        self.save_to_db(events);
    }

    // Only process the permissions message if the timestamp is newer than the one we have in-memory or we don't
    // have this object in memory. We won't have this object in memory in the case where this
    // object is newly granted.
    //
    // Permissions messages actually can't be out-of-order because the rtc server ignores
    // stale messages, but we could get a message that's staler than info compared to the initial load.
    pub fn update_ai_fact(
        &mut self,
        ai_fact: AIFact,
        ai_fact_id: SyncId,
        revision_ts: Option<Revision>,
        ctx: &mut ModelContext<Self>,
    ) {
        self.update_object(CloudAIFactModel::new(ai_fact), ai_fact_id, revision_ts, ctx);
    }

    #[cfg(not(target_family = "wasm"))]
    pub fn update_templatable_mcp_server(
        &mut self,
        templatable_mcp_server: TemplatableMCPServer,
        templatable_mcp_server_id: SyncId,
        revision_ts: Option<Revision>,
        ctx: &mut ModelContext<Self>,
    ) {
        self.update_object(
            CloudTemplatableMCPServerModel::new(templatable_mcp_server),
            templatable_mcp_server_id,
            revision_ts,
            ctx,
        );
    }

    pub fn update_workflow(
        &mut self,
        workflow: Workflow,
        workflow_id: SyncId,
        revision_ts: Option<Revision>,
        ctx: &mut ModelContext<Self>,
    ) {
        self.update_object(
            CloudWorkflowModel::new(workflow),
            workflow_id,
            revision_ts,
            ctx,
        );
    }

    pub fn update_workflow_enum(
        &mut self,
        workflow_enum: WorkflowEnum,
        workflow_enum_id: SyncId,
        revision_ts: Option<Revision>,
        ctx: &mut ModelContext<Self>,
    ) {
        self.update_object(
            CloudWorkflowEnumModel::new(workflow_enum),
            workflow_enum_id,
            revision_ts,
            ctx,
        );
    }

    pub fn update_ambient_agent_environment(
        &mut self,
        environment: AmbientAgentEnvironment,
        environment_id: SyncId,
        revision_ts: Option<Revision>,
        ctx: &mut ModelContext<Self>,
    ) {
        self.update_object(
            CloudAmbientAgentEnvironmentModel::new(environment),
            environment_id,
            revision_ts,
            ctx,
        );
    }

    pub fn update_notebook_data(
        &mut self,
        data: Arc<String>,
        notebook_id: SyncId,
        ctx: &mut ModelContext<Self>,
    ) {
        let cloud_model = CloudModel::as_ref(ctx);
        let revision = cloud_model.current_revision(&notebook_id).cloned();
        if let Some(notebook) = cloud_model.get_notebook(&notebook_id) {
            let new_notebook = CloudNotebookModel {
                title: notebook.model().title.to_owned(),
                data: data.to_string(),
                ai_document_id: notebook.model().ai_document_id,
                conversation_id: notebook.model().conversation_id.clone(),
            };
            self.update_object(new_notebook, notebook_id, revision, ctx);
        } else {
            log::warn!("Expected notebook to be in model with id {notebook_id:?}");
        }
    }

    pub fn update_notebook_title(
        &mut self,
        title: Arc<String>,
        notebook_id: SyncId,
        ctx: &mut ModelContext<Self>,
    ) {
        let cloud_model = CloudModel::as_ref(ctx);
        let revision = cloud_model.current_revision(&notebook_id).cloned();
        if let Some(notebook) = cloud_model.get_notebook(&notebook_id) {
            let new_notebook = CloudNotebookModel {
                title: title.to_string(),
                data: notebook.model().data.to_owned(),
                ai_document_id: notebook.model().ai_document_id,
                conversation_id: notebook.model().conversation_id.clone(),
            };
            self.update_object(new_notebook, notebook_id, revision, ctx);
        } else {
            log::warn!("Expected notebook to be in model with id {notebook_id:?}");
        }
    }

    /// Sets or removes link sharing permissions for a cloud object.
    ///
    /// This function updates the link sharing permissions of a cloud object identified by `server_id`.
    /// It can either set a new access level or remove the existing permissions (if `access_level` is `None`).
    pub fn set_object_link_permissions(
        &mut self,
        server_id: ServerId,
        access_level: Option<SharingAccessLevel>,
        ctx: &mut ModelContext<Self>,
    ) {
        self.update_permissions_pessimistic(
            server_id,
            ctx,
            move |object_client| async move {
                if let Some(access_level) = access_level {
                    object_client
                        .set_object_link_permissions(server_id, access_level)
                        .await
                } else {
                    object_client
                        .remove_object_link_permissions(server_id)
                        .await
                }
            },
            move |me, _, ctx| {
                let uid = server_id.uid();
                let cloud_model = CloudModel::handle(ctx);
                // Mark the change as completed.
                cloud_model.update(ctx, |cloud_model, ctx| {
                    if let Some(obj) = cloud_model.get_mut_by_uid(&uid) {
                        obj.metadata_mut()
                            .pending_changes_statuses
                            .has_pending_permissions_change = false;
                        obj.permissions_mut().anyone_with_link =
                            access_level.map(|access_level| CloudLinkSharing {
                                access_level,
                                source: None,
                            });
                    }
                    ctx.notify();
                });
                // Persist changes in sqlite.
                me.save_in_memory_object_to_sqlite(cloud_model.as_ref(ctx), &uid);
            },
        );
    }

    /// Add guests to an object.
    pub fn add_object_guests(
        &mut self,
        server_id: ServerId,
        guest_emails: Vec<String>,
        access_level: AccessLevel,
        ctx: &mut ModelContext<Self>,
    ) {
        self.update_permissions_pessimistic(
            server_id,
            ctx,
            move |object_client| {
                let guest_emails = guest_emails.clone();
                async move {
                    object_client
                        .add_object_guests(server_id, guest_emails, access_level)
                        .await
                }
            },
            move |me, data, ctx| {
                let uid = server_id.uid();
                me.save_permissions_update(&uid, data, ctx);
            },
        );
    }

    /// Update the access level for guest(s) on an object.
    pub fn update_object_guests(
        &mut self,
        server_id: ServerId,
        guest_emails: Vec<String>,
        access_level: AccessLevel,
        ctx: &mut ModelContext<Self>,
    ) {
        self.update_permissions_pessimistic(
            server_id,
            ctx,
            move |object_client| {
                let guest_emails = guest_emails.clone();
                async move {
                    object_client
                        .update_object_guests(server_id, guest_emails, access_level)
                        .await
                }
            },
            move |me, permissions, ctx| {
                let uid = server_id.uid();
                me.save_permissions_update(
                    &uid,
                    ObjectPermissionsUpdateData {
                        permissions,
                        profiles: vec![],
                    },
                    ctx,
                );
            },
        );
    }

    /// Remove a guest from an object.
    pub fn remove_object_guest(
        &mut self,
        server_id: ServerId,
        guest: GuestIdentifier,
        ctx: &mut ModelContext<Self>,
    ) {
        self.update_permissions_pessimistic(
            server_id,
            ctx,
            move |object_client| {
                let guest = guest.clone();
                async move { object_client.remove_object_guest(server_id, guest).await }
            },
            move |me, permissions, ctx| {
                let uid = server_id.uid();
                me.save_permissions_update(
                    &uid,
                    ObjectPermissionsUpdateData {
                        permissions,
                        // Fun fact: Vec guarantees that a zero-capacity Vec will not allocate.
                        // https://doc.rust-lang.org/std/vec/struct.Vec.html#guarantees
                        profiles: vec![],
                    },
                    ctx,
                );
            },
        );
    }

    /// Add guests to an AI conversation.
    pub fn add_ai_conversation_guests(
        &mut self,
        server_id: ServerId,
        conversation_id: AIConversationId,
        guest_emails: Vec<String>,
        access_level: AccessLevel,
        ctx: &mut ModelContext<Self>,
    ) {
        self.update_ai_conversation_permissions(
            conversation_id,
            "add guests",
            move |object_client| {
                let guest_emails = guest_emails.clone();
                async move {
                    object_client
                        .add_object_guests(server_id, guest_emails, access_level)
                        .await
                }
            },
            |data, ctx| {
                // Update UserProfiles with any new profiles returned
                if !data.profiles.is_empty() {
                    UserProfiles::handle(ctx).update(ctx, |user_profiles, _| {
                        user_profiles.insert_profiles(&data.profiles);
                    });
                }
                Some(data.permissions)
            },
            ctx,
        );
    }

    /// Update guest access for an AI conversation.
    pub fn update_ai_conversation_guests(
        &mut self,
        server_id: ServerId,
        conversation_id: AIConversationId,
        guest_emails: Vec<String>,
        access_level: AccessLevel,
        ctx: &mut ModelContext<Self>,
    ) {
        self.update_ai_conversation_permissions(
            conversation_id,
            "update guests",
            move |object_client| {
                let guest_emails = guest_emails.clone();
                async move {
                    object_client
                        .update_object_guests(server_id, guest_emails, access_level)
                        .await
                }
            },
            |permissions, _ctx| Some(permissions),
            ctx,
        );
    }

    /// Remove a guest from an AI conversation.
    pub fn remove_ai_conversation_guest(
        &mut self,
        server_id: ServerId,
        conversation_id: AIConversationId,
        guest: GuestIdentifier,
        ctx: &mut ModelContext<Self>,
    ) {
        self.update_ai_conversation_permissions(
            conversation_id,
            "remove guest",
            move |object_client| {
                let guest = guest.clone();
                async move { object_client.remove_object_guest(server_id, guest).await }
            },
            |permissions, _ctx| Some(permissions),
            ctx,
        );
    }

    /// Set or remove link sharing permissions for an AI conversation.
    pub fn set_ai_conversation_link_permissions(
        &mut self,
        server_id: ServerId,
        conversation_id: AIConversationId,
        access_level: Option<SharingAccessLevel>,
        ctx: &mut ModelContext<Self>,
    ) {
        self.update_ai_conversation_permissions(
            conversation_id,
            "set link permissions",
            move |object_client| async move {
                if let Some(access_level) = access_level {
                    object_client
                        .set_object_link_permissions(server_id, access_level)
                        .await
                        .map(|_| ())
                } else {
                    object_client
                        .remove_object_link_permissions(server_id)
                        .await
                        .map(|_| ())
                }
            },
            move |_result, ctx| {
                // For link permissions, we manually construct the permissions update
                // since the API only returns success/failure.
                // Use the unified helper that checks both in-memory and historical metadata.
                let mut permissions = BlocklistAIHistoryModel::as_ref(ctx)
                    .get_server_conversation_metadata(&conversation_id)
                    .map(|metadata| metadata.permissions.clone())?;
                permissions.anyone_link_sharing =
                    access_level.map(|level| crate::cloud_object::ServerLinkSharing {
                        access_level: level.into(),
                        source: None,
                    });
                Some(permissions)
            },
            ctx,
        );
    }

    /// Helper for updating AI conversation permissions.
    ///
    /// This centralizes the common pattern of:
    /// 1. Making an API request
    /// 2. Processing the result to extract permissions
    /// 3. Updating BlocklistAIHistoryModel with new permissions
    /// 4. Emitting ConversationMetadataUpdated event
    fn update_ai_conversation_permissions<P, S, R, F>(
        &mut self,
        conversation_id: AIConversationId,
        operation_name: &'static str,
        mut update_fn: P,
        mut get_updated_permissions: F,
        ctx: &mut ModelContext<Self>,
    ) where
        P: 'static + FnMut(Arc<dyn ObjectClient>) -> S,
        S: warpui::r#async::Spawnable + Future<Output = anyhow::Result<R>>,
        <S as Future>::Output: warpui::r#async::SpawnableOutput,
        F: 'static + FnMut(R, &mut AppContext) -> Option<ServerPermissions>,
    {
        let object_client = self.object_client.clone();

        ctx.spawn_with_retry_on_error(
            move || {
                let object_client = object_client.clone();
                update_fn(object_client)
            },
            *ONLINE_ONLY_OPERATION_RETRY_STRATEGY,
            move |_me, res, ctx| match res {
                RequestState::RequestSucceeded(data) => {
                    if let Some(permissions) = get_updated_permissions(data, ctx) {
                        // Update BlocklistAIHistoryModel (handles both in-memory and historical)
                        BlocklistAIHistoryModel::handle(ctx).update(ctx, |model, ctx| {
                            // Get current metadata from either in-memory conversation or historical
                            let current_metadata = model
                                .get_server_conversation_metadata(&conversation_id)
                                .cloned();
                            if let Some(mut metadata) = current_metadata {
                                metadata.permissions = permissions;
                                model.set_server_metadata_for_conversation(
                                    conversation_id,
                                    metadata,
                                    ctx,
                                );
                            }
                        });
                    }
                }
                RequestState::RequestFailedRetryPending(error) => {
                    log::warn!("Failed to {operation_name} for AI conversation: {error}. Retrying");
                }
                RequestState::RequestFailed(error) => {
                    log::warn!(
                        "Failed to {operation_name} for AI conversation: {error}. Not retrying"
                    );
                }
            },
        );
    }

    /// Helper for implementing *pessimistic* permission changes.
    ///
    /// The overall flow for a pessimistic permission change is:
    /// 1. Short-circuit if there's a pending online-only operation, as any optimistic changes it
    ///    made could be overwritten by this pessimistic update.
    /// 2. Mark the object as having a pending permission change.
    /// 3. Make an API request using `update_fn`
    /// 4. On success, persist the results using `on_success`.
    /// 5. In all cases, emit a completion event and mark the object as no longer having a pending
    ///    permissions change.
    fn update_permissions_pessimistic<M, P, S>(
        &mut self,
        server_id: ServerId,
        ctx: &mut ModelContext<Self>,
        mut update_fn: P,
        mut on_success: impl FnMut(&mut Self, M, &mut ModelContext<Self>) + 'static,
    ) where
        P: 'static + FnMut(Arc<dyn ObjectClient>) -> S,
        S: warpui::r#async::Spawnable + Future<Output = anyhow::Result<M>>,
        <S as Future>::Output: warpui::r#async::SpawnableOutput,
    {
        let cloud_model = CloudModel::handle(ctx);
        let uid = server_id.uid();

        let has_pending_change = cloud_model.update(ctx, |cloud_model, ctx| {
            match cloud_model.get_mut_by_uid(&uid) {
                Some(object) if object.metadata().has_pending_online_only_change() => true,
                Some(object) => {
                    object
                        .metadata_mut()
                        .pending_changes_statuses
                        .has_pending_permissions_change = true;
                    ctx.notify();
                    false
                }
                None => false,
            }
        });

        if has_pending_change {
            log::debug!(
                "Not making permissions change to {server_id} due to pending online-only change"
            );
            return;
        }

        let object_client = self.object_client.clone();
        let future = ctx.spawn_with_retry_on_error(
            move || {
                let object_client = object_client.clone();
                update_fn(object_client)
            },
            *ONLINE_ONLY_OPERATION_RETRY_STRATEGY,
            move |me, res, ctx| match res {
                RequestState::RequestSucceeded(data) => {
                    on_success(me, data, ctx);

                    // Clear the pending-permission-change flag.
                    cloud_model.update(ctx, |cloud_model, _| {
                        if let Some(object) = cloud_model.get_mut_by_uid(&uid) {
                            object
                                .metadata_mut()
                                .pending_changes_statuses
                                .has_pending_permissions_change = false;
                        }
                    });

                    ctx.emit(UpdateManagerEvent::ObjectOperationComplete {
                        result: ObjectOperationResult {
                            success_type: OperationSuccessType::Success,
                            operation: ObjectOperation::UpdatePermissions,
                            client_id: None,
                            server_id: Some(server_id),
                            num_objects: None,
                        },
                    });
                    ctx.notify();
                }
                RequestState::RequestFailedRetryPending(error) => {
                    log::warn!("Failed permissions change: {error}. Retrying");
                }
                RequestState::RequestFailed(error) => {
                    CloudModel::handle(ctx).update(ctx, |cloud_model, ctx| {
                        if let Some(obj) = cloud_model.get_mut_by_uid(&uid) {
                            // Un-mark the pending permissions change. This isn't persisted to SQLite.
                            obj.metadata_mut()
                                .pending_changes_statuses
                                .has_pending_permissions_change = false;
                            ctx.notify()
                        }
                    });

                    ctx.emit(UpdateManagerEvent::ObjectOperationComplete {
                        result: ObjectOperationResult {
                            success_type: OperationSuccessType::Failure,
                            operation: ObjectOperation::UpdatePermissions,
                            client_id: None,
                            server_id: Some(server_id),
                            num_objects: None,
                        },
                    });
                    log::warn!("Failed permissions change: {error}. Not retrying");
                    ctx.notify();
                }
            },
        );
        self.spawned_futures.push(future.future_id());
    }

    // This method moves an object from its current location to a new location.
    // Since moving is an online-only operation, this operation does NOT go through the sync queue.
    pub fn duplicate_object(
        &mut self,
        cloud_object_type_and_id: &CloudObjectTypeAndId,
        ctx: &mut ModelContext<Self>,
    ) {
        match cloud_object_type_and_id {
            CloudObjectTypeAndId::Notebook(notebook_id) => {
                self.duplicate_object_internal::<NotebookId, CloudNotebookModel>(notebook_id, ctx);
            }
            CloudObjectTypeAndId::Workflow(workflow_id) => {
                self.duplicate_object_internal::<WorkflowId, CloudWorkflowModel>(workflow_id, ctx);
            }
            CloudObjectTypeAndId::GenericStringObject { .. } => {
                report_error!("Tried to duplicate an unsupported type: json object");
                debug_assert!(false, "Tried to duplicate an unsupported type: json object");
            }
            CloudObjectTypeAndId::Folder(_) => {
                // Duplicating folders not currently supported.
                report_error!("Tried to duplicate an unsupported type: folder");
                debug_assert!(false, "Tried to duplicate an unsupported type: folder");
            }
        }
    }

    fn duplicate_object_internal<K, M>(&mut self, id: &SyncId, ctx: &mut ModelContext<Self>)
    where
        K: HashableId
            + ToServerId
            + std::fmt::Debug
            + Into<String>
            + Clone
            + Copy
            + Send
            + Sync
            + 'static,
        M: CloudModelType<IdType = K, CloudObjectType = GenericCloudObject<K, M>> + 'static,
    {
        let (duplicate_model, client_id, owner, initial_folder_id, entrypoint) = {
            let cloud_model = CloudModel::as_ref(ctx);
            let object: GenericCloudObject<K, M> = cloud_model
                .get_object_of_type(id)
                .expect("object should exist in order to be duplicated")
                .clone();
            let client_id = ClientId::new();
            let owner = object.permissions.owner;
            let initial_folder_id = object.metadata.folder_id;
            let entrypoint = CloudObjectEventEntrypoint::Unknown;
            let mut duplicate_model = object.model().clone();
            let duplicate_name =
                self.get_next_duplicate_object_name(&object as &dyn CloudObject, cloud_model, ctx);
            duplicate_model.set_display_name(&duplicate_name);
            (
                duplicate_model,
                client_id,
                owner,
                initial_folder_id,
                entrypoint,
            )
        };
        self.create_object(
            duplicate_model,
            owner,
            client_id,
            entrypoint,
            true,
            initial_folder_id,
            // When adding the initiated_by parameter to this function call, InitiatedBy::User was set as a default value.
            // This can be changed to InitiatedBy::System if this action was automatically kicked off by the system and we do not want a user facing toast.
            InitiatedBy::User,
            ctx,
        );
    }

    pub fn create_ai_fact(
        &mut self,
        ai_fact: AIFact,
        client_id: ClientId,
        owner: Owner,
        ctx: &mut ModelContext<Self>,
    ) {
        self.create_object(
            CloudAIFactModel::new(ai_fact),
            owner,
            client_id,
            Default::default(),
            false,
            None,
            // When adding the initiated_by parameter to this function call, InitiatedBy::User was set as a default value.
            // This can be changed to InitiatedBy::System if this action was automatically kicked off by the system and we do not want a user facing toast.
            InitiatedBy::User,
            ctx,
        );
    }

    #[cfg(not(target_family = "wasm"))]
    pub fn create_templatable_mcp_server(
        &mut self,
        templatable_mcp_server: TemplatableMCPServer,
        client_id: ClientId,
        owner: Owner,
        initiated_by: InitiatedBy,
        ctx: &mut ModelContext<Self>,
    ) {
        self.create_object(
            CloudTemplatableMCPServerModel::new(templatable_mcp_server),
            owner,
            client_id,
            Default::default(),
            false,
            None,
            initiated_by,
            ctx,
        );
    }

    #[cfg_attr(target_family = "wasm", allow(dead_code))]
    pub fn create_ambient_agent_environment(
        &mut self,
        ambient_agent_environment: AmbientAgentEnvironment,
        client_id: ClientId,
        owner: Owner,
        ctx: &mut ModelContext<Self>,
    ) {
        self.create_object(
            CloudAmbientAgentEnvironmentModel::new(ambient_agent_environment),
            owner,
            client_id,
            Default::default(),
            false,
            None,
            // When adding the initiated_by parameter to this function call, InitiatedBy::User was set as a default value.
            // This can be changed to InitiatedBy::System if this action was automatically kicked off by the system and we do not want a user facing toast.
            InitiatedBy::User,
            ctx,
        )
    }

    #[allow(dead_code)]
    pub fn create_ai_execution_profile(
        &mut self,
        ai_execution_profile: AIExecutionProfile,
        client_id: ClientId,
        owner: Owner,
        ctx: &mut ModelContext<Self>,
    ) {
        self.create_object(
            CloudAIExecutionProfileModel::new(ai_execution_profile),
            owner,
            client_id,
            Default::default(),
            false,
            None,
            // When adding the initiated_by parameter to this function call, InitiatedBy::User was set as a default value.
            // This can be changed to InitiatedBy::System if this action was automatically kicked off by the system and we do not want a user facing toast.
            InitiatedBy::User,
            ctx,
        );
    }

    #[allow(dead_code)]
    pub fn update_ai_execution_profile(
        &mut self,
        ai_execution_profile: AIExecutionProfile,
        ai_execution_profile_id: SyncId,
        revision_ts: Option<Revision>,
        ctx: &mut ModelContext<Self>,
    ) {
        self.update_object(
            CloudAIExecutionProfileModel::new(ai_execution_profile),
            ai_execution_profile_id,
            revision_ts,
            ctx,
        );
    }

    pub fn delete_ai_execution_profile(
        &mut self,
        ai_execution_profile_id: SyncId,
        ctx: &mut ModelContext<Self>,
    ) {
        self.delete_object_by_user(
            CloudObjectTypeAndId::GenericStringObject {
                object_type: GenericStringObjectFormat::Json(JsonObjectType::AIExecutionProfile),
                id: ai_execution_profile_id,
            },
            ctx,
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub fn create_notebook(
        &mut self,
        client_id: ClientId,
        owner: Owner,
        initial_folder_id: Option<SyncId>,
        model: CloudNotebookModel,
        entrypoint: CloudObjectEventEntrypoint,
        force_expand: bool,
        ctx: &mut ModelContext<Self>,
    ) {
        self.create_object(
            model,
            owner,
            client_id,
            entrypoint,
            force_expand,
            initial_folder_id,
            // When adding the initiated_by parameter to this function call, InitiatedBy::User was set as a default value.
            // This can be changed to InitiatedBy::System if this action was automatically kicked off by the system and we do not want a user facing toast.
            InitiatedBy::User,
            ctx,
        );
    }

    fn get_next_duplicate_object_name(
        &self,
        original_cloud_object: &dyn CloudObject,
        cloud_model: &CloudModel,
        app: &AppContext,
    ) -> String {
        let original_name = original_cloud_object.display_name();

        // Iterate through items in the same folder as the original object that are of the
        // same type, and populate a hashset with those names.
        let same_type_and_folder_names = cloud_model
            .active_cloud_objects_in_location_without_descendents(
                original_cloud_object.location(cloud_model, app),
                app,
            )
            .filter(|&object| object.object_type() == original_cloud_object.object_type())
            .map(|object| object.display_name())
            .collect::<HashSet<String>>();

        // Start with "{original_object_name} ({original_object_name's count + 1})".
        // Keep incrementing by one if there already exists an object of the same type in
        // the same folder (using the hashset generated above).
        let mut duplicate_name = get_duplicate_object_name(&original_name);
        while same_type_and_folder_names.contains(&duplicate_name) {
            duplicate_name = get_duplicate_object_name(&duplicate_name);
        }
        duplicate_name
    }

    #[allow(clippy::too_many_arguments)]
    pub fn create_workflow(
        &mut self,
        workflow: Workflow,
        owner: Owner,
        initial_folder_id: Option<SyncId>,
        client_id: ClientId,
        entrypoint: CloudObjectEventEntrypoint,
        force_expand: bool,
        ctx: &mut ModelContext<Self>,
    ) {
        self.create_object(
            CloudWorkflowModel::new(workflow),
            owner,
            client_id,
            entrypoint,
            force_expand,
            initial_folder_id,
            // When adding the initiated_by parameter to this function call, InitiatedBy::User was set as a default value.
            // This can be changed to InitiatedBy::System if this action was automatically kicked off by the system and we do not want a user facing toast.
            InitiatedBy::User,
            ctx,
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub fn create_workflow_enum(
        &mut self,
        workflow_enum: WorkflowEnum,
        owner: Owner,
        client_id: ClientId,
        entrypoint: CloudObjectEventEntrypoint,
        force_expand: bool,
        ctx: &mut ModelContext<Self>,
    ) {
        self.create_object(
            CloudWorkflowEnumModel::new(workflow_enum),
            owner,
            client_id,
            entrypoint,
            force_expand,
            None,
            // When adding the initiated_by parameter to this function call, InitiatedBy::User was set as a default value.
            // This can be changed to InitiatedBy::System if this action was automatically kicked off by the system and we do not want a user facing toast.
            InitiatedBy::User,
            ctx,
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub fn create_folder(
        &mut self,
        name: String,
        owner: Owner,
        client_id: ClientId,
        initial_folder_id: Option<SyncId>,
        force_expand: bool,
        initiated_by: InitiatedBy,
        ctx: &mut ModelContext<Self>,
    ) {
        self.create_object(
            // TODO(INT-789): support creating folders as warp packs
            CloudFolderModel::new(&name, false),
            owner,
            client_id,
            Default::default(),
            force_expand,
            initial_folder_id,
            initiated_by,
            ctx,
        );
    }

    /// Bulk creates a list of generic string objects, all in a single
    /// sqlite write.  More efficient than calling create_object for each object.
    pub fn bulk_create_generic_string_objects<S, T>(
        &mut self,
        owner: Owner,
        inputs: Vec<GenericStringObjectInput<T, S>>,
        ctx: &mut ModelContext<Self>,
    ) where
        T: StringModel<
                CloudObjectType = GenericCloudObject<
                    GenericStringObjectId,
                    GenericStringModel<T, S>,
                >,
            > + 'static,
        S: Serializer<T> + 'static,
    {
        let mut objects = Vec::new();
        for input in inputs {
            let object_id = SyncId::ClientId(input.id);

            // Update in-memory model.
            CloudModel::handle(ctx).update(ctx, |cloud_model, ctx| {
                let object =
                GenericCloudObject::<GenericStringObjectId, GenericStringModel<T, S>>::new_local(
                    input.model,
                    owner,
                    input.initial_folder_id,
                    input.id,
                );
                cloud_model.create_object(object_id, object, ctx);
            });

            let cloud_model = CloudModel::as_ref(ctx);
            if let Some(object) = cloud_model
                .get_object_of_type::<GenericStringObjectId, GenericStringModel<T, S>>(&object_id)
            {
                objects.push(object.clone());
            }
        }

        // Update sqlite with a single bulk request
        self.save_to_db(vec![GenericStringModel::<T, S>::bulk_upsert_event(
            objects
                .iter()
                .map(|object| object.upsert_params(object.object_type()))
                .collect(),
        )]);
    }

    /// Generic function for creating a new cloud object with a given model.
    #[allow(clippy::too_many_arguments)]
    pub fn create_object<K, M>(
        &mut self,
        model: M,
        owner: Owner,
        client_id: ClientId,
        entrypoint: CloudObjectEventEntrypoint,
        force_expand: bool,
        initial_folder_id: Option<SyncId>,
        initiated_by: InitiatedBy,
        ctx: &mut ModelContext<Self>,
    ) where
        K: HashableId
            + ToServerId
            + std::fmt::Debug
            + Into<String>
            + Clone
            + Copy
            + Send
            + Sync
            + 'static,
        M: CloudModelType<IdType = K, CloudObjectType = GenericCloudObject<K, M>> + 'static,
    {
        let object_id = SyncId::ClientId(client_id);
        let auth_state = AuthStateProvider::as_ref(ctx).get();
        let initial_editor = auth_state.user_id();

        // Update in-memory model.
        CloudModel::handle(ctx).update(ctx, |cloud_model, ctx| {
            let mut object = GenericCloudObject::<K, M>::new_local(
                model.clone(),
                owner,
                initial_folder_id,
                client_id,
            );
            object.metadata.current_editor_uid = initial_editor.map(|uid| uid.as_string());
            cloud_model.create_object(object_id, object, ctx);

            if force_expand {
                cloud_model.force_expand_object_and_ancestors(object_id, ctx);
            }
        });

        // Update sqlite.
        let cloud_model = CloudModel::as_ref(ctx);
        if let Some(object) = cloud_model.get_object_of_type::<K, M>(&object_id) {
            self.save_to_db([object.upsert_event()]);
        }
    }

    /// Generic function for updating a cloud object with a new model.
    pub fn update_object<K, M>(
        &mut self,
        model: M,
        object_id: SyncId,
        revision_ts: Option<Revision>,
        ctx: &mut ModelContext<Self>,
    ) where
        K: HashableId
            + ToServerId
            + std::fmt::Debug
            + Into<String>
            + Clone
            + Copy
            + Send
            + Sync
            + 'static,
        M: CloudModelType<IdType = K, CloudObjectType = GenericCloudObject<K, M>> + 'static,
    {
        // Update in-memory model.
        CloudModel::handle(ctx).update(ctx, |cloud_model, ctx| {
            cloud_model.update_object_from_edit(model.clone(), object_id, ctx);
            if let Some(object) = cloud_model.get_mut_by_uid(&object_id.uid()) {
                object.increment_in_flight_request_count();
                ctx.notify();
            }
        });

        // Update sqlite.
        let cloud_model = CloudModel::as_ref(ctx);
        if let Some(object) = cloud_model.get_object_of_type::<K, M>(&object_id) {
            self.save_to_db([object.upsert_event()]);
        };
    }

    // Takes a generic SyncId and records the action.
    pub fn record_object_action(
        &mut self,
        id_and_type: CloudObjectTypeAndId,
        action_type: ObjectActionType,
        data: Option<String>,
        ctx: &mut ModelContext<Self>,
    ) {
        // Take the action timestamp from the client.
        let action_timestamp = Utc::now();

        // Update in-memory model.
        let object_action = ObjectActions::handle(ctx).update(ctx, |object_actions_model, ctx| {
            object_actions_model.insert_action(
                id_and_type.uid(),
                id_and_type.sqlite_uid_hash(),
                action_type.clone(),
                data.clone(),
                action_timestamp,
                ctx,
            )
        });

        // Update sqlite.
        self.save_to_db([ModelEvent::InsertObjectAction { object_action }]);
    }

    /// After a call to RecordObjectAction returns, we remove whichever pending action caused the call from the model.
    fn remove_pending_object_action(
        &mut self,
        uid: &ObjectUid,
        action_timestamp: &DateTime<Utc>,
        ctx: &mut ModelContext<Self>,
    ) {
        ObjectActions::handle(ctx).update(ctx, |object_actions_model, ctx| {
            object_actions_model.remove_pending_action(uid, action_timestamp, ctx);
        });
    }

    fn maybe_overwrite_object_action_history(
        &mut self,
        history: &ObjectActionHistory,
        ctx: &mut ModelContext<Self>,
    ) {
        ObjectActions::handle(ctx).update(ctx, |object_actions_model, ctx| {
            // Accept this action history if we don't have any actions for this object OR the server's latest action
            // for this object is at least as recent as our latest synced action for this object
            let latest_processed_at_ts =
                object_actions_model.get_latest_processed_at_ts(&history.uid);
            if latest_processed_at_ts
                .is_none_or(|client_ts| client_ts <= history.latest_processed_at_timestamp)
            {
                // Overwrite the history for this object.
                object_actions_model.overwrite_action_history_for_object(
                    &history.uid,
                    history.actions.clone(),
                    ctx,
                );
            }
        });
    }

    /// Overwrites the actions in SQLite for a specified set of objects with the actions that
    /// are currently in the ObjectActions singleton model.
    fn sync_actions_for_objects_to_sqlite(
        &mut self,
        object_uids: Vec<&ObjectUid>,
        ctx: &mut ModelContext<Self>,
    ) {
        // Retrieve the objects from the ObjectActions model
        let actions = ObjectActions::handle(ctx).read(ctx, |object_actions_model, _ctx| {
            object_actions_model.get_actions_for_objects(object_uids)
        });

        // Overwrite the actions for those objects in sqlite
        let actions_to_sync: Vec<ObjectAction> = actions.values().flatten().cloned().collect();
        self.save_to_db([ModelEvent::SyncObjectActions { actions_to_sync }]);
    }

    /// Sets the notebooks current editor in memory. SQLite is not updated until we receive
    /// server confirmation.
    fn set_notebook_current_editor(
        &self,
        notebook_id: &SyncId,
        editor_uid: Option<String>,
        ctx: &mut ModelContext<Self>,
    ) {
        CloudModel::handle(ctx).update(ctx, |cloud_model, ctx| {
            if let Some(notebook) = cloud_model.get_notebook_mut(notebook_id) {
                notebook.metadata.set_current_editor(editor_uid);
                ctx.notify();
            }
        });
    }

    pub fn grab_notebook_edit_access(
        &mut self,
        notebook_id: SyncId,
        optimistically_grant_access: bool,
        ctx: &mut ModelContext<Self>,
    ) {
        // If the object isn't known to the server yet, we should not proceed
        let SyncId::ServerId(server_id) = notebook_id else {
            return;
        };

        let auth_state = AuthStateProvider::as_ref(ctx).get();
        let user_uid = auth_state.user_id().unwrap_or_default();
        if optimistically_grant_access {
            self.set_notebook_current_editor(&notebook_id, Some(user_uid.as_string()), ctx);
        }
        let cloud_object_client = self.object_client.clone();
        // Make the request.
        let future = ctx.spawn_with_retry_on_error(
            move || {
                let cloud_object_client = cloud_object_client.clone();
                async move { cloud_object_client.grab_notebook_edit_access(server_id.into()).await }
            },
            *ONLINE_ONLY_OPERATION_RETRY_STRATEGY,
            move |me, res, ctx| match res {
                RequestState::RequestSucceeded(metadata) => {
                    // First, update the local view of metadata.
                    me.store_metadata_update(server_id, metadata, ctx, |_| {});

                    // If we successfully took access from another user, update the in memory editor
                    // and emit an event so we know to switch into edit mode.
                    if !optimistically_grant_access {
                        me.set_notebook_current_editor(
                            &notebook_id,
                            Some(user_uid.as_string()),
                            ctx,
                        );
                        ctx.emit(UpdateManagerEvent::ObjectOperationComplete {
                            result: ObjectOperationResult {
                                success_type: OperationSuccessType::Success,
                                operation: ObjectOperation::TakeEditAccess,
                                client_id: None,
                                server_id: Some(server_id),
                                num_objects: None,
                            },
                        });
                    }
                }
                RequestState::RequestFailedRetryPending(e) => {
                    log::warn!("Failed to grab edit access: {e}. Retrying");
                }
                RequestState::RequestFailed(e) => {
                    // If we are trying to take access, notify the user that the operation failed. If nobody else was
                    // editing, then we optimistically allow the user to proceed and do nothing here.
                    if !optimistically_grant_access {
                        log::warn!("Failed to grab edit access on server: {e}. Not retrying. Edit access not granted on client.");
                        ctx.emit(UpdateManagerEvent::ObjectOperationComplete {
                            result: ObjectOperationResult {
                                success_type: OperationSuccessType::Failure,
                                operation: ObjectOperation::TakeEditAccess,
                                client_id: None,
                                server_id: Some(server_id),
                                num_objects: None,
                            },
                        });
                    } else {
                        log::warn!("Failed to grab edit access on server: {e}. Not retrying. Edit access still granted on client.");
                    }
                    ctx.notify();
                }
            },
        );
        self.spawned_futures.push(future.future_id());
    }

    /// Optimistically gives up edit access for a notebook and sends a request to the server
    /// to update the notebooks current editor. We current do not have a retry protocol
    /// for this request and intentionall do nothing on error. For more info see:
    /// https://docs.google.com/document/d/1KgDFLApPg1uDVP-vOwhZzL1kRIviS8mMECIZg2VCKLY/edit
    pub fn give_up_notebook_edit_access(
        &mut self,
        notebook_id: SyncId,
        ctx: &mut ModelContext<Self>,
    ) {
        // If the object isn't known to the server yet, we should not proceed
        let SyncId::ServerId(server_id) = notebook_id else {
            return;
        };

        let current_editor = CloudViewModel::as_ref(ctx)
            .object_current_editor(&notebook_id.uid(), ctx)
            .unwrap_or(Editor::no_editor());

        // Only give up access if the current user has edit access
        if matches!(current_editor.state, EditorState::CurrentUser) {
            self.set_notebook_current_editor(&notebook_id, None, ctx);
            let object_client = self.object_client.clone();
            // Make the request.
            let future = ctx.spawn_with_retry_on_error(
                move || {
                    let object_client = object_client.clone();
                    async move {
                        object_client
                            .give_up_notebook_edit_access(server_id.into())
                            .await
                    }
                },
                *ONLINE_ONLY_OPERATION_RETRY_STRATEGY,
                move |me, res, ctx| match res {
                    RequestState::RequestSucceeded(new_metadata) => {
                        // If the request was successful, ensure we have the most up to date metadata
                        me.store_metadata_update(server_id, new_metadata, ctx, |_| {});
                    }
                    RequestState::RequestFailedRetryPending(e) => {
                        log::warn!("Failed to give up edit access: {e}. Retrying");
                    }
                    RequestState::RequestFailed(e) => {
                        log::warn!("Failed to give up edit access: {e}. Not retrying");
                    }
                },
            );
            self.spawned_futures.push(future.future_id());
        }
    }

    /// Optimistically marks the object as trashed, updates the metadata sync status to pending, and returns both
    /// the metadata timestamp and the newly-set trashed timestamp. We need to check the metadata timestamp
    /// in the case where we need to revert this (i.e. if there was a rtc message in the meantime, we shouldn't
    /// overwrite the values and don't need to).
    // TODO: we currently set trashed_ts here with the client's clock, but we should revise this metadata flow
    // to get the timestamp from the server instead.
    fn mark_object_trashed_and_return_timestamps(
        &self,
        uid: &ObjectUid,
        ctx: &mut ModelContext<Self>,
    ) -> (Option<ServerTimestamp>, Option<ServerTimestamp>) {
        let timestamp = ServerTimestamp::new(Utc::now());
        CloudModel::handle(ctx).update(ctx, |cloud_model, ctx| {
            if let Some(object) = cloud_model.get_mut_by_uid(uid) {
                // Here, we write a timestamp to the trashed_ts field. The client will eventually update to
                // the canonical version of the timestamp once it receives an rtc message from the server.

                object.metadata_mut().trashed_ts = Some(timestamp);
                object
                    .metadata_mut()
                    .pending_changes_statuses
                    .has_pending_metadata_change = true;
                ctx.emit(CloudModelEvent::ObjectTrashed {
                    type_and_id: object.cloud_object_type_and_id(),
                    source: UpdateSource::Local,
                });
                ctx.notify();
                (
                    object.metadata().metadata_last_updated_ts,
                    object.metadata().trashed_ts,
                )
            } else {
                (None, None)
            }
        })
    }

    pub fn trash_object(&mut self, id: CloudObjectTypeAndId, ctx: &mut ModelContext<Self>) {
        // // If the object isn't known to the server yet, we can't trash it.
        let Some(server_id) = id.server_id() else {
            return;
        };

        let hashed_id = id.uid();
        // If there's a pending online-only operation for this object, don't trash it.
        let Some(has_pending_online_only_operation) =
            CloudModel::handle(ctx).read(ctx, |model, _| {
                model
                    .get_by_uid(&hashed_id)
                    .map(|object| object.metadata().has_pending_online_only_change())
            })
        else {
            return;
        };

        if has_pending_online_only_operation {
            return;
        }

        let (metadata_ts, _trashed_ts) =
            self.mark_object_trashed_and_return_timestamps(&hashed_id, ctx);

        let object_client = self.object_client.clone();

        // Make the request.
        let future = ctx.spawn_with_retry_on_error(
            move || {
                let object_client = object_client.clone();
                async move { object_client.trash_object(server_id).await }
            },
            *ONLINE_ONLY_OPERATION_RETRY_STRATEGY,
            move |me, res, ctx| match res {
                RequestState::RequestSucceeded(_) => {
                    // Mark change as completed.
                    CloudModel::handle(ctx).update(ctx, |cloud_model, _| {
                        if let Some(object) = cloud_model.get_mut_by_uid(&hashed_id) {
                            object
                                .metadata_mut()
                                .pending_changes_statuses
                                .has_pending_metadata_change = false;
                        }

                        // Persist changes in sqlite.
                        let hashed_sqlite_id =
                            server_id.sqlite_type_and_uid_hash(id.object_id_type());
                        me.save_in_memory_object_metadata_to_sqlite(
                            cloud_model,
                            &hashed_id,
                            &hashed_sqlite_id,
                        );
                    });

                    ctx.emit(UpdateManagerEvent::ObjectOperationComplete {
                        result: ObjectOperationResult {
                            success_type: OperationSuccessType::Success,
                            operation: ObjectOperation::Trash,
                            client_id: None,
                            server_id: Some(ServerId::from_string_lossy(&hashed_id)),
                            num_objects: None,
                        },
                    });
                    ctx.notify();
                }
                RequestState::RequestFailedRetryPending(e) => {
                    log::warn!("Failed to trash object: {e}. Retrying");
                }
                RequestState::RequestFailed(e) => {
                    log::warn!("Failed to trash object: {e}. Not retrying");
                    // Since the trashing operation failed, let's return the object to its previous state.
                    CloudModel::handle(ctx).update(ctx, |cloud_model, ctx| {
                        if let Some(obj) = cloud_model.get_mut_by_uid(&hashed_id) {
                            // Only revert the operation if the metadata hasn't changed in the meantime.
                            // If it has (e.g. from an RTC message), that message would have updated the metadata to the latest
                            // server state, so we shouldn't do any further updates here. Otherwise, revert the change we did.
                            let metadata_ts_unchanged =
                                obj.metadata().metadata_last_updated_ts == metadata_ts;
                            if metadata_ts_unchanged {
                                obj.metadata_mut().trashed_ts = None;
                            }

                            obj.metadata_mut()
                                .pending_changes_statuses
                                .has_pending_metadata_change = false;

                            ctx.emit(CloudModelEvent::ObjectUntrashed {
                                type_and_id: obj.cloud_object_type_and_id(),
                                source: UpdateSource::Local,
                            });
                            ctx.notify();
                        }
                    });

                    // Show an error toast to relay the failure to the user.
                    ctx.emit(UpdateManagerEvent::ObjectOperationComplete {
                        result: ObjectOperationResult {
                            success_type: OperationSuccessType::Failure,
                            operation: ObjectOperation::Trash,
                            client_id: None,
                            server_id: Some(ServerId::from_string_lossy(&hashed_id)),
                            num_objects: None,
                        },
                    });
                    ctx.notify();
                }
            },
        );

        self.spawned_futures.push(future.future_id());
    }

    pub fn untrash_object(&mut self, id: CloudObjectTypeAndId, ctx: &mut ModelContext<Self>) {
        // If the object isn't known to the server yet, we can't untrash it.
        let Some(server_id) = id.server_id() else {
            return;
        };

        let hashed_id = id.uid();
        // If there's a pending online-only operation for this object, don't untrash it.
        let Some(has_pending_online_only_operation) =
            CloudModel::handle(ctx).read(ctx, |model, _| {
                model
                    .get_by_uid(&hashed_id)
                    .map(|object| object.metadata().has_pending_online_only_change())
            })
        else {
            return;
        };

        if has_pending_online_only_operation {
            return;
        }

        CloudModel::handle(ctx).update(ctx, |cloud_model, _| {
            if let Some(object) = cloud_model.get_mut_by_uid(&hashed_id) {
                object
                    .metadata_mut()
                    .pending_changes_statuses
                    .pending_untrash = true;
            }
        });

        let object_client = self.object_client.clone();

        // Make the request.
        let future = ctx.spawn_with_retry_on_error(
            move || {
                let object_client = object_client.clone();
                async move { object_client.untrash_object(server_id).await }
            },
            *ONLINE_ONLY_OPERATION_RETRY_STRATEGY,
            move |me, res, ctx| match res {
                RequestState::RequestSucceeded(untrash_result) => {
                    // Mark change as completed.
                    match untrash_result {
                        ObjectMetadataUpdateResult::Failure => {
                            // Mark item as no longer pending.
                            CloudModel::handle(ctx).update(ctx, |cloud_model, _| {
                                if let Some(object) = cloud_model.get_mut_by_uid(&hashed_id) {
                                    object
                                        .metadata_mut()
                                        .pending_changes_statuses
                                        .pending_untrash = false;
                                }
                            });

                            // Show an error toast to relay the failure to the user.
                            ctx.emit(UpdateManagerEvent::ObjectOperationComplete {
                                result: ObjectOperationResult {
                                    success_type: OperationSuccessType::Failure,
                                    operation: ObjectOperation::Untrash,
                                    client_id: None,
                                    server_id: Some(ServerId::from_string_lossy(&hashed_id)),
                                    num_objects: None,
                                },
                            });
                        }
                        ObjectMetadataUpdateResult::Success { metadata } => {
                            me.store_metadata_update(server_id, *metadata, ctx, |object| {
                                object
                                    .metadata_mut()
                                    .pending_changes_statuses
                                    .pending_untrash = false;
                            });

                            // When untrashing an object, we do not optimistically clear its
                            // trashed_ts. Instead, on success, it'll be cleared when the
                            // store_metadata_update call above applies the new metadata from the
                            // server. Once that's done, we can emit an event so callers re-check
                            // trashed_ts.
                            CloudModel::handle(ctx).update(ctx, |cloud_model, ctx| {
                                if let Some(object) = cloud_model.get_by_uid(&hashed_id) {
                                    ctx.emit(CloudModelEvent::ObjectUntrashed {
                                        type_and_id: object.cloud_object_type_and_id(),
                                        source: UpdateSource::Local,
                                    });
                                    ctx.notify();
                                }
                            });

                            ctx.emit(UpdateManagerEvent::ObjectOperationComplete {
                                result: ObjectOperationResult {
                                    success_type: OperationSuccessType::Success,
                                    operation: ObjectOperation::Untrash,
                                    client_id: None,
                                    server_id: Some(ServerId::from_string_lossy(&hashed_id)),
                                    num_objects: None,
                                },
                            });
                        }
                    }

                    ctx.notify();
                }
                RequestState::RequestFailedRetryPending(e) => {
                    log::warn!("Failed to restore object: {e}. Retrying");
                }
                RequestState::RequestFailed(e) => {
                    log::warn!("Failed to restore object: {e}. Not retrying");

                    // Mark item as no longer pending.
                    CloudModel::handle(ctx).update(ctx, |cloud_model, _| {
                        if let Some(object) = cloud_model.get_mut_by_uid(&hashed_id) {
                            object
                                .metadata_mut()
                                .pending_changes_statuses
                                .pending_untrash = false;
                        }
                    });

                    // Show an error toast to relay the failure to the user.
                    ctx.emit(UpdateManagerEvent::ObjectOperationComplete {
                        result: ObjectOperationResult {
                            success_type: OperationSuccessType::Failure,
                            operation: ObjectOperation::Untrash,
                            client_id: None,
                            server_id: Some(ServerId::from_string_lossy(&hashed_id)),
                            num_objects: None,
                        },
                    });

                    ctx.notify();
                }
            },
        );

        self.spawned_futures.push(future.future_id());
    }

    pub fn delete_object_by_user(
        &mut self,
        id: CloudObjectTypeAndId,
        ctx: &mut ModelContext<Self>,
    ) {
        self.delete_object_with_initiated_by(id, InitiatedBy::User, ctx);
    }

    pub fn delete_object_with_initiated_by(
        &mut self,
        id: CloudObjectTypeAndId,
        initiated_by: InitiatedBy,
        ctx: &mut ModelContext<Self>,
    ) {
        // If the object isn't known to the server yet, we can't delete it.
        let Some(server_id) = id.server_id() else {
            return;
        };

        let uid = id.uid();
        // If there's a pending online-only operation for this object, don't delete it.
        let Some((has_pending_online_only_operation, has_pending_delete)) = CloudModel::handle(ctx)
            .read(ctx, |model, _| {
                model.get_by_uid(&uid).map(|object| {
                    (
                        object.metadata().has_pending_online_only_change(),
                        object.metadata().pending_changes_statuses.pending_delete,
                    )
                })
            })
        else {
            return;
        };

        if has_pending_online_only_operation || has_pending_delete {
            return;
        }

        let object_client = self.object_client.clone();

        CloudModel::handle(ctx).update(ctx, |cloud_model, _| {
            if let Some(object) = cloud_model.get_mut_by_uid(&uid) {
                // Mark the object as pending deletion.
                object
                    .metadata_mut()
                    .pending_changes_statuses
                    .pending_delete = true;
            }
        });

        // Make the request.
        let future = ctx.spawn_with_retry_on_error(
            move || {
                let object_client = object_client.clone();
                async move { object_client.delete_object(server_id).await }
            },
            *ONLINE_ONLY_OPERATION_RETRY_STRATEGY,
            move |me, res, ctx| match res {
                RequestState::RequestSucceeded(delete_result) => {
                    match delete_result {
                        ObjectDeleteResult::Success { deleted_ids } => {
                            let num_deleted_objects = me.on_object_delete_success(deleted_ids, ctx);
                            ctx.emit(UpdateManagerEvent::ObjectOperationComplete {
                                result: ObjectOperationResult {
                                    success_type: OperationSuccessType::Success,
                                    operation: ObjectOperation::Delete { initiated_by },
                                    client_id: None,
                                    server_id: Some(ServerId::from_string_lossy(&uid)),
                                    num_objects: Some(num_deleted_objects),
                                },
                            });
                        }
                        ObjectDeleteResult::Failure => {
                            ctx.emit(UpdateManagerEvent::ObjectOperationComplete {
                                result: ObjectOperationResult {
                                    success_type: OperationSuccessType::Failure,
                                    operation: ObjectOperation::Delete { initiated_by },
                                    client_id: None,
                                    server_id: Some(ServerId::from_string_lossy(&uid)),
                                    num_objects: None,
                                },
                            });
                        }
                    }

                    ctx.notify();
                }
                RequestState::RequestFailedRetryPending(e) => {
                    log::warn!("Failed to delete object: {e}. Retrying");
                }
                RequestState::RequestFailed(e) => {
                    log::warn!("Failed to delete object: {e}. Not retrying");

                    // Show an error toast to relay the failure to the user.
                    ctx.emit(UpdateManagerEvent::ObjectOperationComplete {
                        result: ObjectOperationResult {
                            success_type: OperationSuccessType::Failure,
                            operation: ObjectOperation::Delete { initiated_by },
                            client_id: None,
                            server_id: Some(ServerId::from_string_lossy(&uid)),
                            num_objects: None,
                        },
                    });

                    // Reset the delete bit since the request failed.
                    CloudModel::handle(ctx).update(ctx, |cloud_model, _| {
                        if let Some(object) = cloud_model.get_mut_by_uid(&uid) {
                            // Mark the object as pending deletion.
                            object
                                .metadata_mut()
                                .pending_changes_statuses
                                .pending_delete = false;
                        }
                    });

                    ctx.notify();
                }
            },
        );

        self.spawned_futures.push(future.future_id());
    }

    pub fn empty_trash(&mut self, space: Space, ctx: &mut ModelContext<Self>) {
        let object_client = self.object_client.clone();

        let owner = match UserWorkspaces::as_ref(ctx).space_to_owner(space, ctx) {
            Some(owner) => owner,
            None => {
                // TODO: For the Shared space, this should delete every object that's shared with the user
                // and trashed.
                log::warn!("Tried to empty trash in unsupported space {space:?}");
                return;
            }
        };

        // Make the request.
        let future = ctx.spawn_with_retry_on_error(
            move || {
                let object_client = object_client.clone();
                async move { object_client.empty_trash(owner).await }
            },
            *ONLINE_ONLY_OPERATION_RETRY_STRATEGY,
            move |me, res, ctx| match res {
                RequestState::RequestSucceeded(delete_result) => {
                    match delete_result {
                        ObjectDeleteResult::Success { deleted_ids } => {
                            let num_deleted_objects = me.on_object_delete_success(deleted_ids, ctx);

                            if num_deleted_objects == 0 {
                                // Show rejection toast that states there are no objects in the Trash
                                ctx.emit(UpdateManagerEvent::ObjectOperationComplete {
                                    result: ObjectOperationResult {
                                        success_type: OperationSuccessType::Rejection,
                                        operation: ObjectOperation::EmptyTrash,
                                        client_id: None,
                                        server_id: None,
                                        num_objects: Some(num_deleted_objects),
                                    },
                                });
                            } else {
                                // Show success confirmation toast
                                ctx.emit(UpdateManagerEvent::ObjectOperationComplete {
                                    result: ObjectOperationResult {
                                        success_type: OperationSuccessType::Success,
                                        operation: ObjectOperation::EmptyTrash,
                                        client_id: None,
                                        server_id: None,
                                        num_objects: Some(num_deleted_objects),
                                    },
                                });
                            }
                        }
                        ObjectDeleteResult::Failure => {
                            // Show an error toast to relay the failure to the user.
                            ctx.emit(UpdateManagerEvent::ObjectOperationComplete {
                                result: ObjectOperationResult {
                                    success_type: OperationSuccessType::Failure,
                                    operation: ObjectOperation::EmptyTrash,
                                    client_id: None,
                                    server_id: None,
                                    num_objects: Some(0),
                                },
                            });
                        }
                    }

                    ctx.notify();
                }
                RequestState::RequestFailedRetryPending(e) => {
                    log::warn!("Failed to empty trash: {e}. Retrying");
                }
                RequestState::RequestFailed(e) => {
                    log::warn!("Failed to empty trash: {e}. Not retrying");

                    // Show an error toast to relay the failure to the user.
                    ctx.emit(UpdateManagerEvent::ObjectOperationComplete {
                        result: ObjectOperationResult {
                            success_type: OperationSuccessType::Failure,
                            operation: ObjectOperation::EmptyTrash,
                            client_id: None,
                            server_id: None,
                            num_objects: Some(0),
                        },
                    });
                    ctx.notify();
                }
            },
        );

        self.spawned_futures.push(future.future_id());
    }

    pub fn on_object_delete_success(
        &mut self,
        deleted_ids: Vec<SyncId>,
        ctx: &mut ModelContext<'_, UpdateManager>,
    ) -> i32 {
        let cloud_model_handle = CloudModel::handle(ctx);
        let all_object_uids: Vec<ObjectUid> = deleted_ids.iter().map(|&id| id.uid()).collect();

        // This variable counts the number of objects deleted client-side in each Empty Trash action,
        // because the server returns everything in the db, including objects that have already been marked for deletion
        let mut num_deleted_objects = 0;
        let mut sync_ids_and_types: Vec<(SyncId, ObjectIdType)> = Vec::new();
        cloud_model_handle.update(ctx, |cloud_model, ctx| {
            (sync_ids_and_types, num_deleted_objects) =
                cloud_model.delete_objects_by_id(all_object_uids.clone(), ctx);
        });

        // Deleted the actions associated with these objects too.
        ObjectActions::handle(ctx).update(ctx, |object_actions, ctx| {
            for uid in all_object_uids.clone() {
                object_actions.delete_actions_for_object(&uid, ctx);
            }
        });

        // Return early if empty
        if num_deleted_objects == 0 {
            return num_deleted_objects;
        }

        // Delete objects from sqlite. This will also delete their actions.
        self.save_to_db([ModelEvent::DeleteObjects {
            ids: sync_ids_and_types,
        }]);

        num_deleted_objects
    }

    pub fn rename_folder(
        &mut self,
        folder_id: SyncId,
        new_name: String,
        ctx: &mut ModelContext<Self>,
    ) {
        let cloud_model = CloudModel::as_ref(ctx);
        let revision = cloud_model.current_revision(&folder_id).cloned();
        if let Some(folder) = cloud_model.get_folder(&folder_id) {
            let new_folder = CloudFolderModel {
                name: new_name,
                is_open: folder.model().is_open,
                is_warp_pack: folder.model().is_warp_pack,
            };
            self.update_object(new_folder, folder_id, revision, ctx);
        } else {
            log::warn!("Attempted to rename folder that doesn't exist with id: {folder_id:?}");
        }
    }

    /// Persist updated metadata returned by a non-content update API. Because this metadata comes
    /// from an online-only API call, we assume it is always more up-to-date than the local
    /// metadata.
    ///
    /// The caller is responsible for clearing operation-specific pending state via the `update`
    /// function.
    ///
    /// See https://docs.google.com/document/d/1fLfSJu53DAlxeznRUaE3WjqJ2W3qbVIxCOisKdW-yBE/edit
    fn store_metadata_update(
        &mut self,
        server_id: ServerId,
        new_metadata: ServerMetadata,
        ctx: &mut ModelContext<Self>,
        update: impl FnOnce(&mut dyn CloudObject),
    ) {
        let cloud_model_handle = CloudModel::handle(ctx);

        // Update the in-memory metadata.
        let mut hashed_sqlite_id = None;
        cloud_model_handle.update(ctx, |cloud_model, _| {
            if let Some(object) = cloud_model.get_mut_by_uid(&server_id.uid()) {
                object
                    .metadata_mut()
                    .update_from_new_metadata_ts(new_metadata);
                update(object.as_mut());

                hashed_sqlite_id =
                    Some(server_id.sqlite_type_and_uid_hash(object.object_type().into()));
            }
        });

        // If we updated in memory, persist to SQLite.
        if let Some(hashed_sqlite_id) = hashed_sqlite_id {
            self.save_in_memory_object_metadata_to_sqlite(
                cloud_model_handle.as_ref(ctx),
                &server_id.uid(),
                &hashed_sqlite_id,
            );
        }
    }
}

/// Return the newly duplicated object's name based on the original object's name. E.g.:
/// - "my object name" -> "my object name (1)"
pub fn get_duplicate_object_name(original_name: &str) -> String {
    match DUPLICATE_OBJECT_NAME_REGEX
        .captures(original_name)
        .and_then(|caps| caps.get(1))
        .and_then(|num| num.as_str().parse::<usize>().ok())
    {
        Some(num) => {
            let new_num = num.saturating_add(1);

            // edge case check for when the duplicate number is usize::MAX
            if new_num == usize::MAX {
                format!("{original_name} (1)")
            } else {
                DUPLICATE_OBJECT_NAME_REGEX
                    .replace(original_name, format!(" ({new_num})"))
                    .to_string()
            }
        }
        None => format!("{original_name} (1)"),
    }
}

impl Entity for UpdateManager {
    type Event = UpdateManagerEvent;
}

impl SingletonEntity for UpdateManager {}
