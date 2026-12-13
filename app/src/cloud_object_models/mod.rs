//! Concrete Warp cloud object models and typed cloud object aliases (moved from the
//! `cloud_object_models` crate).
//!
//! Each model module owns the model payload for one cloud object family, plus model-specific
//! adapters; native SQLite adapters live under model-local `persistence` modules, while shared
//! persistence infrastructure lives in `cloud_object_persistence`.

// Multiple modules contain `persistence` submodules; it is expected that
// code from the persistence modules is imported with fully-qualified paths.
#![allow(ambiguous_glob_reexports)]

pub mod ai_execution_profile;
pub mod ai_fact;
pub mod cloud_agent_config;
pub mod cloud_environment;
pub mod env_vars;
pub mod folder;
pub mod json_model;
pub mod mcp;
pub mod notebook;
pub mod preference;
pub mod scheduled_ambient_agent;
pub mod server_cloud_object;
pub mod user_profile;
pub mod workflow;
pub mod workflow_enum;

pub use crate::cloud_object_models::mcp::*;
pub use ai_execution_profile::*;
pub use ai_fact::*;
pub use cloud_agent_config::*;
pub use cloud_environment::*;
pub use env_vars::*;
pub use folder::*;
pub use json_model::*;
pub use notebook::*;
pub use preference::*;
pub use scheduled_ambient_agent::*;
pub use server_cloud_object::*;
pub use user_profile::*;
pub use workflow::*;
pub use workflow_enum::*;
