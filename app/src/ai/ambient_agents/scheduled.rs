use std::collections::HashMap;
use std::future::Future;

pub use cloud_object_models::{
    CloudScheduledAmbientAgent, CloudScheduledAmbientAgentModel, ScheduledAmbientAgent,
};
use futures::FutureExt;
use futures::channel::oneshot;
use warp_graphql::queries::get_scheduled_agent_history::ScheduledAgentHistory;
use warpui::{AppContext, Entity, ModelContext, ModelHandle, SingletonEntity};

use crate::cloud_object::model::generic_string_model::StringModel;
use crate::cloud_object::model::json_model::JsonModel;
use crate::cloud_object::model::persistence::CloudModel;
use crate::cloud_object::{
    CloudObjectLookup as _, CloudObjectTypeAndId, GenericStringObjectFormat,
    GenericStringObjectUniqueKey, JsonObjectType, Owner, Revision,
};
use crate::server::cloud_objects::update_manager::{
    ObjectOperation, OperationSuccessType, UpdateManager, UpdateManagerEvent,
};
use crate::server::ids::{ClientId, SyncId};
use crate::server::server_api::ServerApiProvider;
use crate::server::sync_queue::QueueItem;

impl StringModel for ScheduledAmbientAgent {
    type CloudObjectType = CloudScheduledAmbientAgent;

    fn model_type_name(&self) -> &'static str {
        "Scheduled ambient agent"
    }

    fn should_enforce_revisions() -> bool {
        true
    }

    fn model_format() -> GenericStringObjectFormat {
        GenericStringObjectFormat::Json(JsonObjectType::ScheduledAmbientAgent)
    }

    fn display_name(&self) -> String {
        self.name.clone()
    }

    fn update_object_queue_item(
        &self,
        revision_ts: Option<Revision>,
        object: &CloudScheduledAmbientAgent,
    ) -> QueueItem {
        QueueItem::UpdateScheduledAmbientAgent {
            model: object.model().clone().into(),
            id: object.id,
            revision: revision_ts.or(object.metadata.revision),
        }
    }

    fn uniqueness_key(&self) -> Option<GenericStringObjectUniqueKey> {
        None
    }

    fn should_show_activity_toasts() -> bool {
        false
    }

    fn warn_if_unsaved_at_quit() -> bool {
        true
    }
}

impl JsonModel for ScheduledAmbientAgent {
    fn json_object_type() -> JsonObjectType {
        JsonObjectType::ScheduledAmbientAgent
    }
}

pub struct ScheduledAgentManager {
    /// Mapping of channels for schedules that are pending deletion, so that we can
    /// report when they complete from the CLI.
    pending_deletes: HashMap<SyncId, oneshot::Sender<anyhow::Result<()>>>,
}

#[cfg_attr(target_family = "wasm", allow(dead_code))]
impl ScheduledAgentManager {
    pub fn new(ctx: &mut ModelContext<Self>) -> Self {
        ctx.subscribe_to_model(
            &UpdateManager::handle(ctx),
            Self::handle_update_manager_event,
        );

        Self {
            pending_deletes: Default::default(),
        }
    }

    /// List all scheduled ambient agents currently present in the local cloud object store.
    pub fn list_schedules(&self, app: &AppContext) -> Vec<CloudScheduledAmbientAgent> {
        CloudScheduledAmbientAgent::get_all(app)
    }

    /// Get the execution history for a scheduled ambient agent.
    pub fn fetch_schedule_history(
        &self,
        schedule_id: SyncId,
        app: &AppContext,
    ) -> impl warpui::r#async::Spawnable<Output = anyhow::Result<Option<ScheduledAgentHistory>>> + use<>
    {
        let ai_client = ServerApiProvider::as_ref(app).get_ai_client();

        async move {
            let SyncId::ServerId(server_id) = schedule_id else {
                return Ok(None);
            };

            let schedule_id = server_id.to_string();
            let history = ai_client.get_scheduled_agent_history(&schedule_id).await?;
            Ok(Some(history))
        }
    }

    fn handle_update_manager_event(
        &mut self,
        _: ModelHandle<UpdateManager>,
        event: &UpdateManagerEvent,
        _ctx: &mut ModelContext<Self>,
    ) {
        if let UpdateManagerEvent::ObjectOperationComplete { result } = event
            && let ObjectOperation::Delete { .. } = result.operation
            && let Some(server_id) = result.server_id
        {
            let sync_id = SyncId::ServerId(server_id);
            if let Some(tx) = self.pending_deletes.remove(&sync_id) {
                match result.success_type {
                    OperationSuccessType::Success => {
                        let _ = tx.send(Ok(()));
                    }
                    OperationSuccessType::Failure => {
                        let _ = tx.send(Err(anyhow::anyhow!(
                            "Failed to delete scheduled ambient agent"
                        )));
                    }
                    OperationSuccessType::Denied(ref message) => {
                        let _ = tx.send(Err(anyhow::anyhow!("Deletion denied: {}", message)));
                    }
                    OperationSuccessType::Rejection => {
                        let _ = tx.send(Err(anyhow::anyhow!("Deletion rejected by server")));
                    }
                    OperationSuccessType::FeatureNotAvailable => {
                        let _ = tx.send(Err(anyhow::anyhow!(
                            "Scheduled ambient agents not available"
                        )));
                    }
                }
            }
        }
    }

    /// Create a new scheduled ambient agent.
    pub fn create_schedule(
        &mut self,
        config: ScheduledAmbientAgent,
        owner: Owner,
        ctx: &mut ModelContext<Self>,
    ) -> impl Future<Output = anyhow::Result<SyncId>> + Send + 'static + use<> {
        let client_id = ClientId::default();
        let create_future = UpdateManager::handle(ctx).update(ctx, |update_manager, ctx| {
            update_manager.create_scheduled_ambient_agent_online(config, client_id, owner, ctx)
        });
        async move { create_future.await.map(SyncId::ServerId) }
    }

    /// Helper method to fetch a schedule, modify its model, update it, and wait for completion.
    fn modify_schedule<F>(
        &mut self,
        schedule_id: SyncId,
        error_message: &'static str,
        modifier: F,
        ctx: &mut ModelContext<Self>,
    ) -> impl Future<Output = anyhow::Result<()>> + Send + 'static + use<F>
    where
        F: FnOnce(&mut ScheduledAmbientAgent) + Send + 'static,
    {
        let schedule_object = CloudScheduledAmbientAgent::get_by_id(&schedule_id, ctx);

        match schedule_object {
            Some(schedule_obj) => {
                let mut updated_config = schedule_obj.model().string_model.clone();
                modifier(&mut updated_config);

                let revision = schedule_obj.metadata.revision;

                let update_future =
                    UpdateManager::handle(ctx).update(ctx, |update_manager, ctx| {
                        update_manager.update_scheduled_ambient_agent_online(
                            updated_config,
                            schedule_id,
                            revision,
                            ctx,
                        )
                    });

                async move {
                    update_future
                        .await
                        .map_err(|e| anyhow::anyhow!("{}: {}", error_message, e))
                }
                .boxed()
            }
            None => async move { Err(anyhow::anyhow!("Schedule not found")) }.boxed(),
        }
    }

    /// Pause a scheduled ambient agent.
    pub fn pause_schedule(
        &mut self,
        schedule_id: SyncId,
        ctx: &mut ModelContext<Self>,
    ) -> impl Future<Output = anyhow::Result<()>> + Send + 'static + use<> {
        self.modify_schedule(
            schedule_id,
            "Failed to pause schedule",
            |config| config.enabled = false,
            ctx,
        )
    }

    /// Unpause a scheduled ambient agent.
    pub fn unpause_schedule(
        &mut self,
        schedule_id: SyncId,
        ctx: &mut ModelContext<Self>,
    ) -> impl Future<Output = anyhow::Result<()>> + Send + 'static + use<> {
        self.modify_schedule(
            schedule_id,
            "Failed to unpause schedule",
            |config| config.enabled = true,
            ctx,
        )
    }

    /// Delete a scheduled ambient agent.
    pub fn delete_schedule(
        &mut self,
        schedule_id: SyncId,
        ctx: &mut ModelContext<Self>,
    ) -> impl Future<Output = anyhow::Result<()>> + Send + 'static + use<> {
        let id_and_type = CloudObjectTypeAndId::GenericStringObject {
            object_type: GenericStringObjectFormat::Json(JsonObjectType::ScheduledAmbientAgent),
            id: schedule_id,
        };

        let (tx, rx) = oneshot::channel();

        match CloudModel::as_ref(ctx).get_by_uid(&schedule_id.uid()) {
            None => {
                let _ = tx.send(Err(anyhow::anyhow!("Schedule {schedule_id} not found")));
            }
            Some(schedule) => {
                if schedule.metadata().has_pending_online_only_change()
                    || schedule.metadata().pending_changes_statuses.pending_delete
                {
                    let _ = tx.send(Err(anyhow::anyhow!(
                        "Cannot delete schedule with pending changes"
                    )));
                } else {
                    self.pending_deletes.insert(schedule_id, tx);
                    UpdateManager::handle(ctx).update(ctx, |update_manager, ctx| {
                        update_manager.delete_object_by_user(id_and_type, ctx);
                    });
                }
            }
        }

        async move {
            rx.await
                .map_err(|e| anyhow::anyhow!("Failed to delete schedule: {}", e))?
        }
    }
}

impl Entity for ScheduledAgentManager {
    type Event = ();
}

impl SingletonEntity for ScheduledAgentManager {}
