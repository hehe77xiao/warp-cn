//! Local AI execution profiles.
//!
//! Profiles bundle model + autonomy permissions + command/directory allow/deny
//! lists into a switchable local configuration. The collection is persisted as
//! the `agents.execution_profiles` structured setting in the current surface's
//! `settings.toml`; there is no cloud sync.

mod config;
pub mod profiles;

pub use config::{AIExecutionProfile, ExecutionProfileId, ExecutionProfilesConfig};
pub use profiles::AIExecutionProfilesModel;

pub use crate::ai::blocklist::{
    ActionPermission, AskUserQuestionPermission, RunAgentsPermission, WriteToPtyPermission,
};
