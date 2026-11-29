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

#[derive(Clone, Debug, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PurchaseAddOnCreditsPolicy {
    pub enabled: bool,
    /// When `enabled` is false, allows purchasing add-on credit packs at a
    /// `price_premium_bps` surcharge over list price (e.g. on the Free plan).
    #[serde(default)]
    pub premium_enabled: bool,
    /// Surcharge in basis points applied to list prices when purchasing via
    /// the premium path (1000 bps = +10%). 0 for standard purchasing plans.
    #[serde(default)]
    pub price_premium_bps: i32,
}

impl PurchaseAddOnCreditsPolicy {
    /// Whether this plan may purchase add-on credit packs at all, either at
    /// list price (`enabled`) or at a premium surcharge (`premium_enabled`).
    pub fn allows_purchases(&self) -> bool {
        self.enabled || self.premium_enabled
    }

    /// The surcharge in basis points applied to pack list prices. 0 whenever
    /// standard (list price) purchasing is enabled — standard purchasing
    /// wins if the server ever sends both flags.
    pub fn effective_premium_bps(&self) -> i32 {
        if !self.enabled && self.premium_enabled {
            self.price_premium_bps
        } else {
            0
        }
    }
}

/// Plan terms carried by the user's own tier rather than a workspace's. A teamless user's only
/// workspace is the server's placeholder, which the client drops, so this is the only place
/// their plan terms survive.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UserTier {
    pub purchase_policy: Option<PurchaseAddOnCreditsPolicy>,
    pub charge_unit: ChargeUnit,
}
