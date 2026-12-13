//! Shared SQLite persistence infrastructure for Warp cloud objects (moved from the
//! `cloud_object_persistence` crate).
//!
//! It owns model-agnostic persistence helpers for object metadata, permissions, refresh
//! scheduling, callback-based object upsert and delete operations, and generic string
//! object table access.

pub mod objects;
mod refresh;

pub use objects::{
    CloudObjectReadContext, GenericStringObjectPersistenceData, delete_cloud_object,
    delete_generic_string_object, id_from_metadata, increment_retry_count,
    load_cloud_object_read_context, mark_object_as_synced, read_generic_string_object_rows,
    to_cloud_object_metadata, update_object_after_server_creation, update_object_metadata,
    upsert_cloud_object, upsert_generic_string_objects,
};
pub use refresh::{read_time_of_next_force_object_refresh, record_time_of_next_refresh};
