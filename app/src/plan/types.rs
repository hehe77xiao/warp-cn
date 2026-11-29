// Policy value types that outlive the org/team policy layer: the local agent and usage
// displays read them, but no admin policy feeds them in this build.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::ai::execution_profiles::{
    ActionPermission, ComputerUsePermission, WriteToPtyPermission,
};
use crate::settings::AgentModeCommandExecutionPredicate;

/// The unit a plan charges AI usage in, as the server states it on the tier. The rollout signal
/// for dollars-first displays: while a plan charges in credits, the credit figures stay
/// authoritative even when a response also carries cents.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChargeUnit {
    #[default]
    Credits,
    /// US cents: usage is billed in dollars.
    Cents,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum AdminEnablementSetting {
    Disable,
    Enable,
    #[default]
    RespectUserSetting,
}

/// The AI autonomy policy an admin has imposed, in the shape the enforcement paths
/// consume: `None` on a field means no admin override, so the user's execution profile
/// decides.
///
/// Both admin layers lower into this one type. The workspace layer stores it directly on
/// [`WorkspaceSettings`]; a team's effective policy arrives as [`TeamAiAutonomySettings`]
/// and converts via its `From` impl. The team shape's extra structure —
/// [`EnforceableSetting`]'s `is_enforced_by_workspace` and [`SplitListSetting`]'s
/// per-layer entries — records which admin layer contributed a value, which is an admin-UI
/// concern rather than part of the policy, so it does not survive the conversion.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct AiAutonomySettings {
    pub apply_code_diffs_setting: Option<ActionPermission>,
    pub read_files_setting: Option<ActionPermission>,
    pub read_files_allowlist: Option<Vec<PathBuf>>,
    pub execute_commands_setting: Option<ActionPermission>,
    pub execute_commands_allowlist: Option<Vec<AgentModeCommandExecutionPredicate>>,
    pub execute_commands_denylist: Option<Vec<AgentModeCommandExecutionPredicate>>,
    pub write_to_pty_setting: Option<WriteToPtyPermission>,
    pub computer_use_setting: Option<ComputerUsePermission>,
}

impl AiAutonomySettings {
    pub fn has_any_overrides(&self) -> bool {
        self.apply_code_diffs_setting.is_some()
            || self.read_files_setting.is_some()
            || self.read_files_allowlist.is_some()
            || self.execute_commands_setting.is_some()
            || self.execute_commands_allowlist.is_some()
            || self.execute_commands_denylist.is_some()
            || self.write_to_pty_setting.is_some()
            || self.computer_use_setting.is_some()
    }

    pub fn has_override_for_code_diffs(&self) -> bool {
        self.apply_code_diffs_setting.is_some()
    }

    pub fn has_override_for_read_files(&self) -> bool {
        self.read_files_setting.is_some()
    }

    pub fn has_override_for_read_files_allowlist(&self) -> bool {
        self.read_files_allowlist.is_some()
    }

    pub fn has_override_for_execute_commands(&self) -> bool {
        self.execute_commands_setting.is_some()
    }

    pub fn has_override_for_execute_commands_allowlist(&self) -> bool {
        self.execute_commands_allowlist.is_some()
    }

    pub fn has_override_for_execute_commands_denylist(&self) -> bool {
        self.execute_commands_denylist.is_some()
    }

    pub fn has_override_for_write_to_pty(&self) -> bool {
        self.write_to_pty_setting.is_some()
    }

    pub fn has_override_for_computer_use(&self) -> bool {
        self.computer_use_setting.is_some()
    }
}
