use std::cell::RefCell;
use std::collections::HashMap;

use cloud_object_models::CloudFolder;
use warp_graphql::scalars::time::ServerTimestamp;
use warpui::{AppContext, Entity, ModelContext, ModelHandle, SingletonEntity};

use super::persistence::{CloudModel, CloudModelEvent};
use crate::cloud_object::{CloudObject, CloudObjectLocation, Space};
use crate::server::ids::{ObjectUid, SyncId};

/// Singleton model for storing and querying the data and logic logic needed by various view, based on the information
/// stored in [CloudModel]. As a general, rule, any new API that requires logic beyond just retrieving the raw value
/// in [CloudModel], should be stored here. This includes logic such as object trashed status
/// and object location.
///
/// Any API added to this model should be unit tested in model_test.rs
pub struct CloudViewModel {
    folder_timestamp_cache: FolderTimestampCache,
}

type FolderTimestampCache = RefCell<HashMap<SyncId, ServerTimestamp>>;

pub enum CloudViewModelEvent {
    /// A model change has invalidated object sort timestamps.
    SortTimestampsChanged,
}

impl CloudViewModel {
    pub fn new(ctx: &mut ModelContext<Self>) -> Self {
        ctx.subscribe_to_model(&CloudModel::handle(ctx), Self::handle_cloud_model_event);
        Self {
            folder_timestamp_cache: Default::default(),
        }
    }

    #[cfg(test)]
    pub fn mock(ctx: &mut ModelContext<Self>) -> Self {
        Self::new(ctx)
    }

    /// Get the [`Space`] that contains an object.
    pub fn object_space(&self, id: &ObjectUid, app: &AppContext) -> Option<Space> {
        CloudModel::as_ref(app)
            .get_by_uid(id)
            .map(|object| object.space(app))
    }

    /// Get the timestamp to sort `object` according to `timestamp_kind`.
    pub fn object_sorting_timestamp(
        &self,
        object: &dyn CloudObject,
        timestamp_kind: UpdateTimestamp,
        app: &AppContext,
    ) -> Option<ServerTimestamp> {
        match timestamp_kind {
            // When sorting in the trash, we only ever consider the object's own trashed timestamp.
            // For trashed folders, their indirectly-trashed children will not have a trashed_ts,
            // so there's no need to recurse.
            UpdateTimestamp::Trashed => object.metadata().trashed_ts,
            // When sorting in the main index, we consider all of the children of a folder. This
            // can be expensive, so it's cached.
            UpdateTimestamp::Revision => {
                self.sorting_timestamp_rec(object, CloudModel::as_ref(app), app)
            }
        }
    }

    /// Calculate the sorting timestamp for `object`:
    /// * For a folder, this is the max of the folder's timestamp and all of its children's timestamps
    ///   (recursively, for sub-folders).
    /// * For other objects, this is the object's own timestamp.
    fn sorting_timestamp_rec(
        &self,
        object: &dyn CloudObject,
        cloud_model: &CloudModel,
        app: &AppContext,
    ) -> Option<ServerTimestamp> {
        let folder: Option<&CloudFolder> = object.into();
        match folder {
            // For non-folder objects, always use the object's own timestamp.
            None => object.metadata().revision.map(Into::into),
            Some(folder) => self
                .folder_timestamp_cache
                // Skip the cache if it's already mutably borrowed. This should not happen in practice,
                // because the UI framework is single-threaded.
                .try_borrow()
                .ok()
                .and_then(|cache| cache.get(&folder.id).cloned())
                .or_else(|| {
                    let max_child_timestamp = cloud_model
                        .active_cloud_objects_in_location_without_descendents(
                            CloudObjectLocation::Folder(folder.id),
                            app,
                        )
                        // TODO(ben): This check won't be needed soon.
                        .filter(|child| child.permissions().owner == folder.permissions().owner)
                        .filter_map(|child| self.sorting_timestamp_rec(child, cloud_model, app))
                        .max();
                    // The `Ord` implementation of `Option` always considers `None` less than
                    // `Some`.
                    let folder_timestamp = folder.metadata().revision.map(Into::into);
                    let timestamp = max_child_timestamp.max(folder_timestamp);

                    if let Some(timestamp) = timestamp
                        && let Ok(mut cache) = self.folder_timestamp_cache.try_borrow_mut()
                    {
                        cache.insert(folder.id, timestamp);
                    }

                    timestamp
                }),
        }
    }

    fn handle_cloud_model_event(
        &mut self,
        _: ModelHandle<CloudModel>,
        event: &CloudModelEvent,
        ctx: &mut ModelContext<Self>,
    ) {
        match event {
            CloudModelEvent::ObjectUpdated { type_and_id, .. }
            | CloudModelEvent::ObjectTrashed { type_and_id, .. }
            | CloudModelEvent::ObjectUntrashed { type_and_id, .. }
            | CloudModelEvent::ObjectPermissionsUpdated { type_and_id, .. } => {
                // If an object is updated, we need to recompute the timestamps of its parents.
                if self.invalidate_object_timestamps(&type_and_id.uid(), CloudModel::as_ref(ctx)) {
                    ctx.emit(CloudViewModelEvent::SortTimestampsChanged);
                }
            }
            CloudModelEvent::ObjectMoved {
                from_folder,
                to_folder,
                ..
            } => {
                // Both the old parent and the new parent need to be invalidated, since this object
                // could affect the sort timestamp of both. Even if the moved object were a folder,
                // its own sort timestamp isn't affected.
                let cloud_model = CloudModel::as_ref(ctx);
                let old_parent_changed = from_folder.is_some_and(|folder_id| {
                    self.invalidate_folder_timestamps(&folder_id, cloud_model)
                });
                let new_parent_changed = to_folder.is_some_and(|folder_id| {
                    self.invalidate_folder_timestamps(&folder_id, cloud_model)
                });
                if old_parent_changed || new_parent_changed {
                    ctx.emit(CloudViewModelEvent::SortTimestampsChanged);
                }
            }
            CloudModelEvent::ObjectCreated { type_and_id } => {
                // There are three cases for an ObjectCreated event:
                // 1. We created a new object locally (in which case type_and_id is a client ID)
                // 2. We were notified about a new object from the server.
                // 3. A locally-created object was saved to the server, so we now have a server ID
                //    for it.
                // Because we sort on server timestamps, only the second or third cases can affect
                // sorting.
                if type_and_id.has_server_id()
                    && self
                        .invalidate_object_timestamps(&type_and_id.uid(), CloudModel::as_ref(ctx))
                {
                    ctx.emit(CloudViewModelEvent::SortTimestampsChanged);
                }
            }
            CloudModelEvent::ObjectDeleted { folder_id, .. } => {
                if let Some(folder_id) = folder_id
                    && self.invalidate_folder_timestamps(folder_id, CloudModel::as_ref(ctx))
                {
                    ctx.emit(CloudViewModelEvent::SortTimestampsChanged);
                }
            }
            CloudModelEvent::NotebookEditorChangedFromServer { .. }
            | CloudModelEvent::ObjectForceExpanded { .. }
            | CloudModelEvent::ObjectSynced { .. }
            | CloudModelEvent::InitialLoadCompleted
            | CloudModelEvent::EnvironmentLastTaskRunTimestampsUpdated => (),
        }
    }

    /// Invalidate all cached timestamps for the object with the given ID, and its parents.
    fn invalidate_object_timestamps(&mut self, uid: &ObjectUid, cloud_model: &CloudModel) -> bool {
        let Some(object) = cloud_model.get_by_uid(uid) else {
            return false;
        };
        let folder: Option<&CloudFolder> = object.into();
        match folder {
            Some(folder) => self.invalidate_folder_timestamps(&folder.id, cloud_model),
            None => {
                if let Some(parent_id) = object.metadata().folder_id {
                    self.invalidate_folder_timestamps(&parent_id, cloud_model)
                } else {
                    false
                }
            }
        }
    }

    /// Invalidate all cached timestamps for the given folder and its parents.
    fn invalidate_folder_timestamps(
        &mut self,
        folder_id: &SyncId,
        cloud_model: &CloudModel,
    ) -> bool {
        let had_revision_ts = self
            .folder_timestamp_cache
            .borrow_mut()
            .remove(folder_id)
            .is_some();

        let had_parent_ts = cloud_model
            .get_folder(folder_id)
            .and_then(|folder| folder.metadata().folder_id.as_ref())
            .is_some_and(|parent| self.invalidate_folder_timestamps(parent, cloud_model));
        had_revision_ts || had_parent_ts
    }
}

impl Entity for CloudViewModel {
    type Event = CloudViewModelEvent;
}

/// Mark CloudViewModel as global application state.
impl SingletonEntity for CloudViewModel {}

/// The timestamp to use when sorting objects by their last updated time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum UpdateTimestamp {
    /// Sort objects by their revision timestamp, when they were last edited.
    #[default]
    Revision,
    /// Sort objects by their trashed timestamp.
    Trashed,
}
