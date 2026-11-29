//! Fork replacement for the removed workspace/team plan layer.
//!
//! Upstream resolved AI plan entitlements and admin policies through `UserWorkspaces`: a
//! team-scoped admin policy when a window had a team selected, the current workspace's value
//! when it did not, and a per-getter fallback when there was no workspace at all. This fork
//! ships with cloud services blocked (`BlockWarpCloudServices`, default on), so the metadata
//! fetch never succeeds and every read already landed on that last fallback.
//!
//! Each function here pins that fallback as the only answer, keeping a blocked-cloud build's
//! behavior byte-for-byte unchanged while removing the data layer that computed it. A getter
//! whose fallback denied is left denying; one that permitted is left permitting. Nothing here
//! widens access relative to today.

use settings::Setting;
use warp_core::features::FeatureFlag;
use warpui::{AppContext, SingletonEntity};

use crate::auth::AuthStateProvider;
use crate::settings::AgentModeCommandExecutionPredicate;
use crate::workspaces::workspace::{
    AdminEnablementSetting, AiAutonomySettings, ChargeUnit, HostEnablementSetting, LlmHostSettings,
    PurchaseAddOnCreditsPolicy, UgcCollectionEnablementSetting,
};

/// Whether active AI may run at all. Upstream proxied this to "any active AI feature is
/// toggleable", which is true for a user with no workspace.
pub fn is_active_ai_allowed() -> bool {
    true
}

pub fn is_prompt_suggestions_toggleable() -> bool {
    true
}

pub fn is_code_suggestions_toggleable() -> bool {
    true
}

pub fn is_next_command_enabled() -> bool {
    true
}

pub fn is_git_operations_ai_enabled() -> bool {
    true
}

pub fn is_voice_enabled() -> bool {
    cfg!(feature = "voice_input")
}

/// Upstream gated BYO keys behind the Build plan and left solo users to the `SoloUserByok`
/// flag; with no workspace the flag decided. This fork's `direct_llm_backend` builds serve
/// inference in-process, so the paywall must not hide the user's own keys.
pub fn is_byo_api_key_enabled(app: &AppContext) -> bool {
    if AuthStateProvider::as_ref(app)
        .get()
        .is_anonymous_or_logged_out()
    {
        return false;
    }
    #[cfg(feature = "direct_llm_backend")]
    {
        return true;
    }
    #[cfg(not(feature = "direct_llm_backend"))]
    FeatureFlag::SoloUserByok.is_enabled()
}

pub fn is_byo_endpoint_enabled(app: &AppContext) -> bool {
    if cfg!(feature = "direct_llm_backend") {
        return true;
    }
    !AuthStateProvider::as_ref(app)
        .get()
        .is_anonymous_or_logged_out()
}

pub fn is_byo_endpoint_enabled_for_any_team(app: &AppContext) -> bool {
    is_byo_endpoint_enabled(app)
}

/// No workspace tier means no member-configurable add-on purchases.
pub fn purchase_policy() -> Option<PurchaseAddOnCreditsPolicy> {
    None
}

pub fn charge_unit() -> ChargeUnit {
    ChargeUnit::default()
}

/// Without a plan that manages credentials centrally there is no admin restriction to enforce,
/// so the member's own keys and endpoints apply.
pub fn are_member_byo_keys_allowed() -> bool {
    true
}

pub fn are_member_byo_endpoints_allowed() -> bool {
    true
}

/// Admin-managed hosts (`AWS_Bedrock`, Gemini Enterprise) and team-provisioned keys only exist
/// in workspace metadata, so none of them are available.
pub fn is_managed_byok_byoe_enabled() -> bool {
    false
}

pub fn has_team_byo_endpoint() -> bool {
    false
}

pub fn has_team_first_party_key() -> bool {
    false
}

pub fn aws_bedrock_host_settings() -> Option<&'static LlmHostSettings> {
    None
}

pub fn is_aws_bedrock_available() -> bool {
    false
}

pub fn is_aws_bedrock_credentials_enabled() -> bool {
    false
}

pub fn is_aws_bedrock_credentials_enabled_for_any_team() -> bool {
    false
}

pub fn aws_bedrock_host_enablement_setting() -> HostEnablementSetting {
    HostEnablementSetting::default()
}

pub fn is_gemini_enterprise_available() -> bool {
    false
}

pub fn is_gemini_enterprise_credentials_enabled() -> bool {
    false
}

pub fn is_gemini_enterprise_credentials_toggleable() -> bool {
    matches!(
        HostEnablementSetting::default(),
        HostEnablementSetting::RespectUserSetting
    )
}

pub fn gemini_enterprise_host_enablement_setting() -> HostEnablementSetting {
    HostEnablementSetting::default()
}

pub fn get_agent_attribution_setting() -> AdminEnablementSetting {
    AdminEnablementSetting::default()
}

pub fn is_anyone_with_link_sharing_enabled() -> bool {
    true
}

pub fn is_direct_link_sharing_enabled() -> bool {
    true
}

pub fn ai_autonomy_settings() -> AiAutonomySettings {
    AiAutonomySettings::default()
}

/// Every autonomy setting is unset, which upstream read as "no admin override", so the
/// feature set stays available.
pub fn is_ai_autonomy_allowed() -> bool {
    true
}

pub fn is_ai_allowed_in_remote_sessions() -> bool {
    true
}

pub fn sandboxed_agent_execute_commands_denylist() -> Option<Vec<AgentModeCommandExecutionPredicate>>
{
    None
}

pub fn get_remote_session_regex_list() -> &'static [regex::Regex] {
    &[]
}

pub fn get_ugc_collection_enablement_setting() -> UgcCollectionEnablementSetting {
    UgcCollectionEnablementSetting::default()
}

pub fn get_cloud_conversation_storage_enablement_setting() -> AdminEnablementSetting {
    AdminEnablementSetting::default()
}

/// Enterprise secret redaction is a workspace setting; without one it stays off.
pub fn is_enterprise_secret_redaction_enabled() -> bool {
    false
}

/// Teams never existed here, so the aggregated team answer is the default one.
/// Fork: there is no org policy layer, so codebase context follows the global AI switch plus
/// the user's own setting -- exactly what upstream yields for a user with no teams
/// (`teams_allow_codebase_context` falls back to `AdminEnablementSetting::default()`).
pub fn is_codebase_context_enabled(app: &AppContext) -> bool {
    crate::settings::AISettings::as_ref(app).is_any_ai_enabled(app)
        && *crate::settings::CodeSettings::as_ref(app)
            .codebase_context_enabled
            .value()
}

pub fn teams_allow_codebase_context() -> AdminEnablementSetting {
    AdminEnablementSetting::default()
}
