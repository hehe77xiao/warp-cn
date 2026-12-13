//! Low-level, model-agnostic cloud object substrate (moved from the `cloud_objects` crate).
//!
//! It owns server-facing identifiers, user identifiers, object metadata, object type and format
//! definitions, and drive primitives that do not depend on concrete Warp object models.

pub mod auth;
pub mod cloud_object;
pub mod drive;
pub mod ids;

pub use auth::UserUid;
