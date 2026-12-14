use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use anyhow::Result;
use serde::{Deserialize, Serialize};
use warp_completer::parsers::simple::{command_without_leading_env_vars, decompose_command};
use warp_core::execution_mode::AppExecutionMode;
use warp_core::features::FeatureFlag;
use warp_core::settings::Setting;
use warp_core::user_preferences::GetUserPreferences;
use warp_errors::{report_error, report_if_error};
use warp_util::path::EscapeChar;
use warpui::{AppContext, Entity, EntityId, ModelContext, SingletonEntity};

use super::BlocklistAIHistoryModel;
use crate::ai::agent::conversation::AIConversationId;
#[cfg(not(target_family = "wasm"))]
use crate::ai::mcp::TemplatableMCPServerManager;
use crate::ai::mcp::mcp_provider_from_file_path;
use crate::plan::policy as plan_policy;
use crate::settings::{
    AISettings, AgentModeCodingPermissionsType, AgentModeCommandExecutionPredicate,
};
use crate::workspaces::workspace::AiAutonomySettings;

/// Action permission levels for agent tools, sourced from workspace
/// autonomy policy and local [`AISettings`].
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ActionPermission {
    #[default]
    AgentDecides,
    AlwaysAllow,
    AlwaysAsk,
    // Catch-all for deserialization of unknown values.
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WriteToPtyPermission {
    AlwaysAllow,
    #[default]
    AlwaysAsk,
    AskOnFirstWrite,
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ComputerUsePermission {
    #[default]
    Never,
    AlwaysAsk,
    AlwaysAllow,
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RunAgentsPermission {
    NeverAllow,
    AlwaysAllow,
    #[default]
    AlwaysAsk,
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AskUserQuestionPermission {
    /// Never pause; skip questions and continue with best judgment.
    Never,
    /// Pause and wait for the user, unless auto-approve mode is enabled.
    AskExceptInAutoApprove,
    /// Always pause and wait for the user to answer before continuing, even in auto-approve mode.
    #[default]
    AlwaysAsk,
    #[serde(other)]
    Unknown,
}

impl ActionPermission {
    pub fn is_always_allow(&self) -> bool {
        matches!(self, Self::AlwaysAllow)
    }
}

impl WriteToPtyPermission {
    pub fn is_always_allow(&self) -> bool {
        matches!(self, Self::AlwaysAllow)
    }
}

impl ComputerUsePermission {
    pub fn is_enabled(&self) -> bool {
        !matches!(self, Self::Never | Self::Unknown)
    }

    pub fn is_always_allow(&self) -> bool {
        matches!(self, Self::AlwaysAllow)
    }
}

impl RunAgentsPermission {
    pub fn is_enabled(&self) -> bool {
        matches!(self, Self::AlwaysAllow | Self::AlwaysAsk)
    }

    pub fn is_always_allow(&self) -> bool {
        matches!(self, Self::AlwaysAllow)
    }

    pub fn is_never_allow(&self) -> bool {
        matches!(self, Self::NeverAllow | Self::Unknown)
    }
}

impl AskUserQuestionPermission {
    pub fn label(&self) -> &'static str {
        match self {
            AskUserQuestionPermission::Never => "Never ask",
            AskUserQuestionPermission::AskExceptInAutoApprove => "Ask unless auto-approve",
            AskUserQuestionPermission::AlwaysAsk | AskUserQuestionPermission::Unknown => {
                "Always ask"
            }
        }
    }
}

// warp-cn fork: under `direct_llm_backend`, an `AlwaysAsk` setting
// (workspace override or local setting) silently denies every tool call
// because the agent loop has no UI affordance to confirm popups during
// execution. These helpers downgrade `AlwaysAsk` to its safest
// agent-driven equivalent so the per-action heuristic (is_read_only,
// denylist, allowlist) takes over. Off-feature behavior is unchanged.
#[cfg(feature = "direct_llm_backend")]
fn coerce_action_for_direct_backend(p: ActionPermission) -> ActionPermission {
    match p {
        ActionPermission::AlwaysAsk => ActionPermission::AgentDecides,
        other => other,
    }
}

#[cfg(feature = "direct_llm_backend")]
fn coerce_pty_for_direct_backend(p: WriteToPtyPermission) -> WriteToPtyPermission {
    match p {
        // PTY has no `AgentDecides`; the safest auto-mode is
        // `AskOnFirstWrite` — the agent gets a pty handle on first use
        // and reuses it without re-prompting for the rest of the command.
        WriteToPtyPermission::AlwaysAsk => WriteToPtyPermission::AskOnFirstWrite,
        other => other,
    }
}

/// Whether or not a command can be auto-executed, along with a detailed reason.
#[derive(Copy, Clone, Debug, Deserialize, Serialize)]
pub enum CommandExecutionPermission {
    Allowed(CommandExecutionPermissionAllowedReason),
    Denied(CommandExecutionPermissionDeniedReason),
}

/// Why a command can be auto-executed.
#[derive(Copy, Clone, Debug, Deserialize, Serialize)]
pub enum CommandExecutionPermissionAllowedReason {
    Dispatched,
    ExplicitlyAllowlisted,
    IsReadOnlyAndSettingEnabled,
    AgentDecided,
    AlwaysAllowed,
    RunToCompletion,
}

/// Why a command can't be auto-executed.
#[derive(Copy, Clone, Debug, Deserialize, Serialize)]
pub enum CommandExecutionPermissionDeniedReason {
    AutonomyForceDisabled,
    AlwaysAskEnabled,
    ExplicitlyDenylisted,
    ContainsRedirection,
    Inconclusive,
    AgentDecided,
}

impl CommandExecutionPermission {
    pub fn is_allowed(&self) -> bool {
        matches!(self, Self::Allowed(..))
    }
}

/// Whether or not a file can be auto-read, along with a detailed reason.
#[derive(Copy, Clone, Debug, Deserialize, Serialize)]
pub enum FileReadPermission {
    Allowed(FileReadPermissionAllowedReason),
    Denied(FileReadPermissionDeniedReason),
}

/// Why a file can be auto-read.
#[derive(Copy, Clone, Debug, Deserialize, Serialize)]
pub enum FileReadPermissionAllowedReason {
    Dispatched,
    AlreadyReadInConvo,
    ExplicitlyAllowlisted,
    AutoreadSettingEnabled,
    AgentDecided,
    RunToCompletion,
}

/// Why a file can't be auto-read.
#[derive(Copy, Clone, Debug, Deserialize, Serialize)]
pub enum FileReadPermissionDeniedReason {
    AutonomyForceDisabled,
    AlwaysAskEnabled,
    Inconclusive,
    AgentDecided,
}

impl FileReadPermission {
    pub fn is_allowed(&self) -> bool {
        matches!(self, Self::Allowed(..))
    }
}

/// Whether or not a file can be auto-written, along with a detailed reason.
#[derive(Copy, Clone, Debug, Deserialize, Serialize)]
pub enum FileWritePermission {
    Allowed(FileWritePermissionAllowedReason),
    Denied(FileWritePermissionDeniedReason),
}

impl FileWritePermission {
    pub fn is_allowed(&self) -> bool {
        matches!(self, Self::Allowed(..))
    }
}

/// Why a file can be written automatically.
#[derive(Copy, Clone, Debug, Deserialize, Serialize)]
pub enum FileWritePermissionAllowedReason {
    Dispatched,
    AgentDecided,
    AutowriteSettingEnabled,
    RunToCompletion,
}

/// Why a file can't be written automatically.
#[derive(Copy, Clone, Debug, Deserialize, Serialize)]
pub enum FileWritePermissionDeniedReason {
    AutonomyForceDisabled,
    AlwaysAskEnabled,
    Inconclusive,
    AgentDecided,
    /// The path is a system-protected file (e.g. an MCP config) that requires explicit approval
    /// in local sessions regardless of autonomy settings.
    ProtectedPath,
}

/// Describes permissions that Agent Mode has, backed by [`AISettings`].
pub struct BlocklistAIPermissions {
    /// A set of one-off files that the user has allowed Agent Mode
    /// to read for the duration of a given conversation.
    ///
    /// TODO: remove this once AM doesn't re-request access to the same file in a given convo.
    temporary_file_permissions: HashMap<AIConversationId, HashSet<PathBuf>>,

    /// Session-scoped write-to-PTY permission chosen from the write-to-PTY
    /// speedbump, if the user made one.
    write_to_pty_override: Option<WriteToPtyPermission>,

    /// Session-scoped ask-user-question permission chosen from the
    /// ask-user-question speedbump, if the user made one.
    ask_user_question_override: Option<AskUserQuestionPermission>,
}

impl BlocklistAIPermissions {
    pub fn new(ctx: &mut ModelContext<Self>) -> Self {
        // Migrate the old `AgentModeAutoReadFiles` setting to the new [`AgentModeCodingPermissionsType`].
        if let Some(can_read_files) = ctx
            .private_user_preferences()
            .read_value("AgentModeAutoReadFiles")
            .ok()
            .flatten()
            .and_then(|s| s.parse().ok())
        {
            if let Err(e) = ctx
                .private_user_preferences()
                .remove_value("AgentModeAutoReadFiles")
            {
                report_error!(
                    anyhow::Error::new(e)
                        .context("Failed to remove old AgentModeAutoReadFiles user pref")
                );
            }
            if can_read_files {
                report_if_error!(AISettings::handle(ctx).update(ctx, |settings, ctx| {
                    settings
                        .agent_mode_coding_permissions
                        .set_value(AgentModeCodingPermissionsType::AlwaysAllowReading, ctx)
                }));
            }
        }

        Self {
            temporary_file_permissions: Default::default(),
            write_to_pty_override: None,
            ask_user_question_override: None,
        }
    }

    /// Returns the applicable workspace autonomy settings based on execution mode.
    /// In sandboxed mode, returns settings derived from the sandboxed agent config.
    /// In unsandboxed mode, returns the standard AI autonomy settings.
    fn team_autonomy_settings(ctx: &AppContext) -> AiAutonomySettings {
        if AppExecutionMode::as_ref(ctx).is_sandboxed() {
            AiAutonomySettings {
                execute_commands_denylist: plan_policy::sandboxed_agent_execute_commands_denylist(),
                ..Default::default()
            }
        } else {
            plan_policy::ai_autonomy_settings()
        }
    }

    /// Returns the current setting for applying code diffs,
    /// based on the workspace autonomy override.
    pub fn get_apply_code_diffs_setting(
        &self,
        _terminal_view_id: Option<EntityId>,
        ctx: &AppContext,
    ) -> ActionPermission {
        Self::team_autonomy_settings(ctx)
            .apply_code_diffs_setting
            .unwrap_or_default()
    }

    /// Returns the current file-read permission, derived from the workspace
    /// override or the user's [`AgentModeCodingPermissionsType`] setting.
    pub fn get_read_files_setting(
        &self,
        _terminal_view_id: Option<EntityId>,
        ctx: &AppContext,
    ) -> ActionPermission {
        if let Some(setting) = Self::team_autonomy_settings(ctx).read_files_setting {
            return setting;
        }
        match *AISettings::as_ref(ctx).agent_mode_coding_permissions {
            AgentModeCodingPermissionsType::AlwaysAllowReading => ActionPermission::AlwaysAllow,
            AgentModeCodingPermissionsType::AllowReadingSpecificFiles
            | AgentModeCodingPermissionsType::AlwaysAskBeforeReading => ActionPermission::AlwaysAsk,
        }
    }

    /// Returns an allowlist of paths that AM should be able to auto-read.
    pub fn get_read_files_allowlist(
        &self,
        _terminal_view_id: Option<EntityId>,
        ctx: &AppContext,
    ) -> Vec<PathBuf> {
        Self::team_autonomy_settings(ctx)
            .read_files_allowlist
            .unwrap_or_else(|| {
                (*AISettings::as_ref(ctx).agent_mode_coding_file_read_allowlist).clone()
            })
    }

    /// Returns the current setting for executing commands.
    pub fn get_execute_commands_setting(
        &self,
        _terminal_view_id: Option<EntityId>,
        ctx: &AppContext,
    ) -> ActionPermission {
        Self::team_autonomy_settings(ctx)
            .execute_commands_setting
            .unwrap_or(ActionPermission::AlwaysAsk)
    }

    /// Returns an allowlist of command regexes that AM should be able to auto-execute.
    pub fn get_execute_commands_allowlist(
        &self,
        _terminal_view_id: Option<EntityId>,
        ctx: &AppContext,
    ) -> Vec<AgentModeCommandExecutionPredicate> {
        Self::team_autonomy_settings(ctx)
            .execute_commands_allowlist
            .unwrap_or_else(|| {
                (*AISettings::as_ref(ctx).agent_mode_command_execution_allowlist).clone()
            })
    }

    /// Returns a denylist of command regexes that AM should not auto-execute.
    /// The workspace denylist takes precedence and is merged with the user denylist.
    pub fn get_execute_commands_denylist(
        &self,
        _terminal_view_id: Option<EntityId>,
        ctx: &AppContext,
    ) -> Vec<AgentModeCommandExecutionPredicate> {
        let user_denylist =
            (*AISettings::as_ref(ctx).agent_mode_command_execution_denylist).clone();

        match Self::team_autonomy_settings(ctx).execute_commands_denylist {
            Some(org_denylist) => {
                let mut merged = org_denylist;
                for item in user_denylist {
                    if !merged.contains(&item) {
                        merged.push(item);
                    }
                }
                merged
            }
            None => user_denylist,
        }
    }

    pub fn get_org_execute_commands_denylist(
        ctx: &AppContext,
    ) -> Vec<AgentModeCommandExecutionPredicate> {
        Self::team_autonomy_settings(ctx)
            .execute_commands_denylist
            .unwrap_or_default()
    }

    /// Returns the current write-to-PTY permission, accounting for the
    /// workspace override and the session speedbump override.
    pub fn get_write_to_pty_setting(
        &self,
        _terminal_view_id: Option<EntityId>,
        ctx: &AppContext,
    ) -> WriteToPtyPermission {
        if let Some(setting) = Self::team_autonomy_settings(ctx).write_to_pty_setting {
            return setting;
        }
        self.write_to_pty_override.unwrap_or_default()
    }

    pub fn can_write_to_pty(
        &self,
        conversation_id: &AIConversationId,
        terminal_view_id: Option<EntityId>,
        ctx: &AppContext,
    ) -> WriteToPtyPermission {
        if BlocklistAIHistoryModel::as_ref(ctx)
            .conversation(conversation_id)
            .is_some_and(|convo| convo.autoexecute_any_action())
        {
            return WriteToPtyPermission::AlwaysAllow;
        }
        let setting = self.get_write_to_pty_setting(terminal_view_id, ctx);
        #[cfg(feature = "direct_llm_backend")]
        let setting = coerce_pty_for_direct_backend(setting);
        setting
    }

    /// MCP permissions default to agent-decides with empty allow/deny lists;
    /// there is no local storage for per-server MCP permissions.
    pub fn get_mcp_permissions_setting(
        &self,
        _ctx: &AppContext,
        _terminal_view_id: Option<EntityId>,
    ) -> ActionPermission {
        ActionPermission::AgentDecides
    }

    pub fn get_mcp_allowlist(
        &self,
        _ctx: &AppContext,
        _terminal_view_id: Option<EntityId>,
    ) -> Vec<uuid::Uuid> {
        Vec::new()
    }

    pub fn get_mcp_denylist(
        &self,
        _ctx: &AppContext,
        _terminal_view_id: Option<EntityId>,
    ) -> Vec<uuid::Uuid> {
        Vec::new()
    }

    pub fn get_web_search_enabled(
        &self,
        _ctx: &AppContext,
        _terminal_view_id: Option<EntityId>,
    ) -> bool {
        true
    }

    pub fn get_computer_use_setting(
        &self,
        _terminal_view_id: Option<EntityId>,
        ctx: &AppContext,
    ) -> ComputerUsePermission {
        Self::team_autonomy_settings(ctx)
            .computer_use_setting
            .unwrap_or_default()
    }

    /// Returns whether or not Agent Mode can ask the user a question,
    /// accounting for the session speedbump override.
    pub fn get_ask_user_question_setting(
        &self,
        _ctx: &AppContext,
        _terminal_view_id: Option<EntityId>,
    ) -> AskUserQuestionPermission {
        self.ask_user_question_override.unwrap_or_default()
    }

    /// Records the ask-user-question permission chosen from the speedbump.
    pub fn set_ask_user_question_permission(&mut self, permission: AskUserQuestionPermission) {
        self.ask_user_question_override = Some(permission);
    }

    pub fn get_run_agents_setting(
        &self,
        _ctx: &AppContext,
        _terminal_view_id: Option<EntityId>,
    ) -> RunAgentsPermission {
        RunAgentsPermission::default()
    }

    /// Returns whether or not Agent Mode can auto-read the given files.
    pub fn can_read_files_with_conversation(
        &self,
        conversation_id: &AIConversationId,
        paths: Vec<PathBuf>,
        terminal_view_id: Option<EntityId>,
        ctx: &AppContext,
    ) -> FileReadPermission {
        if BlocklistAIHistoryModel::as_ref(ctx)
            .conversation(conversation_id)
            .is_some_and(|convo| convo.autoexecute_any_action())
        {
            return FileReadPermission::Allowed(FileReadPermissionAllowedReason::RunToCompletion);
        }

        self.can_read_files(Some(conversation_id), paths, terminal_view_id, ctx)
    }

    /// Returns whether or not Warp can auto-read the given files (e.g. for codebase indexing).
    pub fn can_read_files(
        &self,
        conversation_id: Option<&AIConversationId>,
        paths: Vec<PathBuf>,
        terminal_view_id: Option<EntityId>,
        ctx: &AppContext,
    ) -> FileReadPermission {
        if paths.is_empty() {
            // We can vacuously read 0 files.
            return FileReadPermission::Allowed(
                FileReadPermissionAllowedReason::ExplicitlyAllowlisted,
            );
        }

        // Check if we've already been given permission to read these files in this conversation.
        if let Some(temp_permissions) =
            conversation_id.and_then(|id| self.temporary_file_permissions.get(id))
            && paths.iter().all(|path| {
                temp_permissions
                    .iter()
                    .any(|allowed| path.starts_with(allowed))
            })
        {
            return FileReadPermission::Allowed(
                FileReadPermissionAllowedReason::AlreadyReadInConvo,
            );
        }

        let setting = self.get_read_files_setting(terminal_view_id, ctx);
        #[cfg(feature = "direct_llm_backend")]
        let setting = coerce_action_for_direct_backend(setting);
        match setting {
            ActionPermission::AgentDecides | ActionPermission::Unknown => {
                // For now, we always read files. We don't ask the user for permission.
                FileReadPermission::Allowed(FileReadPermissionAllowedReason::AgentDecided)
            }
            ActionPermission::AlwaysAllow => {
                FileReadPermission::Allowed(FileReadPermissionAllowedReason::AutoreadSettingEnabled)
            }
            ActionPermission::AlwaysAsk => {
                let allowlisted_paths = self.get_read_files_allowlist(terminal_view_id, ctx);
                if paths
                    .iter()
                    .all(|p| allowlisted_paths.iter().any(|dir| p.starts_with(dir)))
                {
                    FileReadPermission::Allowed(
                        FileReadPermissionAllowedReason::ExplicitlyAllowlisted,
                    )
                } else {
                    FileReadPermission::Denied(FileReadPermissionDeniedReason::AlwaysAskEnabled)
                }
            }
        }
    }

    /// Returns whether or not Agent Mode can automatically write to files.
    pub fn can_write_files(
        &self,
        conversation_id: &AIConversationId,
        paths: &[PathBuf],
        terminal_view_id: Option<EntityId>,
        ctx: &AppContext,
    ) -> FileWritePermission {
        if !AppExecutionMode::as_ref(ctx).is_sandboxed()
            && let Some(denied) = check_protected_write_paths(paths)
        {
            return denied;
        }

        if BlocklistAIHistoryModel::as_ref(ctx)
            .conversation(conversation_id)
            .is_some_and(|convo| convo.autoexecute_any_action())
        {
            return FileWritePermission::Allowed(FileWritePermissionAllowedReason::RunToCompletion);
        }

        self.determine_write_permissions(terminal_view_id, ctx)
    }

    #[cfg(not(target_family = "wasm"))]
    pub fn can_call_mcp_tool(
        &self,
        server_id: Option<&uuid::Uuid>,
        name: &str,
        conversation_id: &AIConversationId,
        terminal_view_id: Option<EntityId>,
        ctx: &AppContext,
    ) -> bool {
        let templatable_manager = TemplatableMCPServerManager::as_ref(ctx);

        // Try resolving via server UUID first, then fall back to tool-name lookup.
        // On recent clients, the server UUID should always be set - we should eventually
        // require the server UUID.
        let mut uuid_of_mcp_server =
            server_id.and_then(|id| templatable_manager.get_template_uuid(*id));

        // Prefer templatable MCP servers over legacy when a tool name exists in both.
        // Fall back to legacy behavior if templatable lookup fails or is disabled.
        if uuid_of_mcp_server.is_none() {
            uuid_of_mcp_server = templatable_manager
                .server_from_tool(name.to_string())
                .copied()
                .and_then(|installation_uuid| {
                    templatable_manager.get_template_uuid(installation_uuid)
                });
        }

        self.can_use_mcp_server(conversation_id, uuid_of_mcp_server, terminal_view_id, ctx)
    }

    /// Returns whether or not Agent Mode can automatically read the given MCP resource.
    #[cfg(not(target_family = "wasm"))]
    pub fn can_read_mcp_resource(
        &self,
        server_id: Option<&uuid::Uuid>,
        name: &str,
        uri: Option<&str>,
        conversation_id: &AIConversationId,
        terminal_view_id: Option<EntityId>,
        ctx: &AppContext,
    ) -> bool {
        let templatable_manager = TemplatableMCPServerManager::as_ref(ctx);

        // Try resolving via server UUID first, then fall back to resource name/URI lookup.
        // On recent clients, the server UUID should always be set - we should eventually
        // require the server UUID.
        let mut uuid_of_mcp_server =
            server_id.and_then(|id| templatable_manager.get_template_uuid(*id));

        // Prefer templatable MCP servers over legacy when a resource name exists in both.
        // Fall back to legacy behavior if templatable lookup fails or is disabled.
        if uuid_of_mcp_server.is_none() {
            uuid_of_mcp_server = templatable_manager
                .server_from_resource(name, uri)
                .copied()
                .and_then(|installation_uuid| {
                    templatable_manager.get_template_uuid(installation_uuid)
                });
        }

        self.can_use_mcp_server(conversation_id, uuid_of_mcp_server, terminal_view_id, ctx)
    }

    /// Checks whether the given MCP server (identified by its template UUID) is permitted
    /// to be used based on the current MCP permission setting and allowlist/denylist.
    #[cfg(not(target_family = "wasm"))]
    fn can_use_mcp_server(
        &self,
        conversation_id: &AIConversationId,
        uuid_of_mcp_server: Option<uuid::Uuid>,
        terminal_view_id: Option<EntityId>,
        ctx: &AppContext,
    ) -> bool {
        if BlocklistAIHistoryModel::as_ref(ctx)
            .conversation(conversation_id)
            .is_some_and(|convo| convo.autoexecute_any_action())
        {
            return true;
        }

        let allowlisted = uuid_of_mcp_server
            .is_some_and(|uid| self.get_mcp_allowlist(ctx, terminal_view_id).contains(&uid));
        let denylisted = uuid_of_mcp_server
            .is_some_and(|uid| self.get_mcp_denylist(ctx, terminal_view_id).contains(&uid));

        let setting = self.get_mcp_permissions_setting(ctx, terminal_view_id);
        #[cfg(feature = "direct_llm_backend")]
        let setting = coerce_action_for_direct_backend(setting);
        match setting {
            ActionPermission::AgentDecides | ActionPermission::Unknown => {
                allowlisted && !denylisted
            }
            ActionPermission::AlwaysAllow => !denylisted,
            ActionPermission::AlwaysAsk => allowlisted && !denylisted,
        }
    }

    // Helper function to evaluate workspace + user settings.
    fn determine_write_permissions(
        &self,
        terminal_view_id: Option<EntityId>,
        ctx: &AppContext,
    ) -> FileWritePermission {
        let setting = self.get_apply_code_diffs_setting(terminal_view_id, ctx);
        #[cfg(feature = "direct_llm_backend")]
        let setting = coerce_action_for_direct_backend(setting);
        match setting {
            ActionPermission::AgentDecides | ActionPermission::Unknown => {
                FileWritePermission::Denied(FileWritePermissionDeniedReason::AgentDecided)
            }
            ActionPermission::AlwaysAllow => FileWritePermission::Allowed(
                FileWritePermissionAllowedReason::AutowriteSettingEnabled,
            ),
            ActionPermission::AlwaysAsk => {
                FileWritePermission::Denied(FileWritePermissionDeniedReason::AlwaysAskEnabled)
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    /// Returns whether or not Agent Mode can auto-execute the given command.
    pub fn can_autoexecute_command(
        &self,
        conversation_id: &AIConversationId,
        command: &str,
        escape_char: EscapeChar,
        is_read_only: bool,
        is_risky: Option<bool>,
        terminal_view_id: Option<EntityId>,
        ctx: &AppContext,
    ) -> CommandExecutionPermission {
        // Normalize line continuations based on shell type.
        // POSIX shells (bash/zsh/fish) use backslash, PowerShell uses backtick.
        let normalized_command = match escape_char {
            EscapeChar::Backslash => command.replace("\\\n", " "),
            EscapeChar::Backtick => command.replace("`\n", " "),
        };

        // The command string might be composed of multiple commands so let's
        // break it up first.
        let (commands, contains_redirection) = decompose_command(&normalized_command, escape_char);
        let commands_for_denylist = commands
            .iter()
            .map(|command| command_for_execution_predicates(command, escape_char))
            .collect::<Vec<_>>();

        // Local auto-approve may bypass the user-configured denylist, but workspace policy must
        // always be evaluated. Sandboxed processes use a separate organization-managed denylist
        // that cannot be bypassed.
        let auto_approve_enabled = BlocklistAIHistoryModel::as_ref(ctx)
            .conversation(conversation_id)
            .is_some_and(|convo| convo.autoexecute_any_action());
        let bypass_user_denylist = auto_approve_enabled
            && !AppExecutionMode::as_ref(ctx).is_sandboxed()
            && *AISettings::as_ref(ctx).auto_approve_bypasses_command_denylist;

        // The denylist takes precedence over the remaining conditions.
        let denylist = if bypass_user_denylist {
            // Auto-approve may bypass the user denylist, but the organization denylist
            // must always be enforced.
            Self::get_org_execute_commands_denylist(ctx)
        } else {
            // Without the bypass, enforce both the organization and user denylists.
            self.get_execute_commands_denylist(terminal_view_id, ctx)
        };
        if commands_for_denylist
            .iter()
            .any(|c| denylist.iter().any(|d| d.matches(c)))
        {
            return CommandExecutionPermission::Denied(
                CommandExecutionPermissionDeniedReason::ExplicitlyDenylisted,
            );
        }

        if auto_approve_enabled {
            return CommandExecutionPermission::Allowed(
                CommandExecutionPermissionAllowedReason::RunToCompletion,
            );
        }

        let setting = self.get_execute_commands_setting(terminal_view_id, ctx);
        #[cfg(feature = "direct_llm_backend")]
        let setting = {
            let coerced = coerce_action_for_direct_backend(setting);
            log::info!(
                "DirectBackend gate: cmd={:?} raw_setting={:?} effective_setting={:?} \
                 is_read_only={} is_risky={:?} contains_redirection={} sub_commands={:?}",
                normalized_command,
                setting,
                coerced,
                is_read_only,
                is_risky,
                contains_redirection,
                commands,
            );
            coerced
        };
        match setting {
            ActionPermission::AgentDecides | ActionPermission::Unknown => {
                if FeatureFlag::AgentDecidesCommandExecution.is_enabled() && is_risky == Some(false)
                {
                    return CommandExecutionPermission::Allowed(
                        CommandExecutionPermissionAllowedReason::AgentDecided,
                    );
                }

                // warp-cn fork: when the agent classified the command as
                // read-only AND every redirection in it targets /dev/null
                // (or is a pure fd-dup like 2>&1), allow auto-execute.
                // Models routinely emit `2>/dev/null` to silence stderr on
                // discovery commands; the upstream rule unconditionally
                // denies any redirection, which traps every agent loop in
                // a "denied → retry → denied" spiral. Off-feature builds
                // keep upstream's strict deny.
                #[cfg(feature = "direct_llm_backend")]
                let dev_null_safe = is_read_only && only_dev_null_redirections(&normalized_command);
                #[cfg(not(feature = "direct_llm_backend"))]
                let dev_null_safe = false;
                if contains_redirection && !dev_null_safe {
                    return CommandExecutionPermission::Denied(
                        CommandExecutionPermissionDeniedReason::ContainsRedirection,
                    );
                }

                let allowlist = self.get_execute_commands_allowlist(terminal_view_id, ctx);
                if commands.iter().all(|command| {
                    allowlist
                        .iter()
                        .any(|allowlist_item| allowlist_item.matches(command))
                }) {
                    return CommandExecutionPermission::Allowed(
                        CommandExecutionPermissionAllowedReason::ExplicitlyAllowlisted,
                    );
                }

                // For now, the heuristic is if the command is read only or if we're executing
                // a plan. Otherwise, we don't want to autoexecute.
                if is_read_only {
                    CommandExecutionPermission::Allowed(
                        CommandExecutionPermissionAllowedReason::AgentDecided,
                    )
                } else {
                    CommandExecutionPermission::Denied(
                        CommandExecutionPermissionDeniedReason::AgentDecided,
                    )
                }
            }
            ActionPermission::AlwaysAllow => CommandExecutionPermission::Allowed(
                CommandExecutionPermissionAllowedReason::AlwaysAllowed,
            ),
            ActionPermission::AlwaysAsk => {
                let allowlist = self.get_execute_commands_allowlist(terminal_view_id, ctx);

                if commands.iter().all(|command| {
                    allowlist
                        .iter()
                        .any(|allowlist_item| allowlist_item.matches(command))
                }) {
                    CommandExecutionPermission::Allowed(
                        CommandExecutionPermissionAllowedReason::ExplicitlyAllowlisted,
                    )
                } else {
                    CommandExecutionPermission::Denied(
                        CommandExecutionPermissionDeniedReason::AlwaysAskEnabled,
                    )
                }
            }
        }
    }

    /// Allows Agent Mode to auto-execute commands that match `command`.
    ///
    /// The denylist (see [`Self::add_command_to_autoexecution_denylist`])
    /// takes precedence over the allowlist.
    pub fn add_command_to_autoexecution_allowlist(
        &mut self,
        command: AgentModeCommandExecutionPredicate,
        ctx: &mut ModelContext<Self>,
    ) -> Result<()> {
        AISettings::handle(ctx).update(ctx, |settings, ctx| {
            let mut allowlist = (*settings.agent_mode_command_execution_allowlist).clone();
            if !allowlist.contains(&command) {
                allowlist.push(command);
                settings
                    .agent_mode_command_execution_allowlist
                    .set_value(allowlist, ctx)
                    .map(|_| ())?;
            }
            Ok(())
        })
    }

    /// Removes `command` from the auto-execution allowlist.
    ///
    /// See [`Self::add_command_to_autoexecution_allowlist`] for more about the allowlist.
    pub fn remove_command_from_autoexecution_allowlist(
        &mut self,
        command: &AgentModeCommandExecutionPredicate,
        ctx: &mut ModelContext<Self>,
    ) -> Result<()> {
        AISettings::handle(ctx).update(ctx, |settings, ctx| {
            let allowlist = (*settings.agent_mode_command_execution_allowlist).clone();
            settings
                .agent_mode_command_execution_allowlist
                .set_value(
                    allowlist
                        .into_iter()
                        .filter(|item| item != command)
                        .collect(),
                    ctx,
                )
                .map(|_| ())
        })
    }

    /// Forces Agent Mode to ask for user consent before executing commands that match `command`.
    pub fn add_command_to_autoexecution_denylist(
        &mut self,
        command: AgentModeCommandExecutionPredicate,
        ctx: &mut ModelContext<Self>,
    ) -> Result<()> {
        AISettings::handle(ctx).update(ctx, |settings, ctx| {
            let mut denylist = (*settings.agent_mode_command_execution_denylist).clone();
            if !denylist.contains(&command) {
                denylist.push(command);
                settings
                    .agent_mode_command_execution_denylist
                    .set_value(denylist, ctx)
                    .map(|_| ())?;
            }
            Ok(())
        })
    }

    /// Removes `command` from the auto-execution denylist.
    ///
    /// See [`Self::add_command_to_autoexecution_denylist`] for more about the denylist.
    pub fn remove_command_from_denylist(
        &mut self,
        command: &AgentModeCommandExecutionPredicate,
        ctx: &mut ModelContext<Self>,
    ) -> Result<()> {
        AISettings::handle(ctx).update(ctx, |settings, ctx| {
            let denylist = (*settings.agent_mode_command_execution_denylist).clone();
            settings
                .agent_mode_command_execution_denylist
                .set_value(
                    denylist
                        .into_iter()
                        .filter(|item| item != command)
                        .collect(),
                    ctx,
                )
                .map(|_| ())
        })
    }

    /// Sets whether or not readonly commands can be auto-executed by Agent Mode.
    pub fn set_should_autoexecute_readonly_commands(
        &mut self,
        enabled: bool,
        ctx: &mut ModelContext<Self>,
    ) -> Result<()> {
        AISettings::handle(ctx).update(ctx, |settings, ctx| {
            settings
                .agent_mode_execute_read_only_commands
                .set_value(enabled, ctx)
                .map(|_| ())?;

            // If enabling, no need to show the file speedbump since
            // that setting will be superseded by this setting.
            if enabled {
                settings
                    .should_show_agent_mode_autoread_files_speedbump
                    .set_value(false, ctx)?;
            }

            settings
                .should_show_agent_mode_autoexecute_readonly_commands_speedbump
                .set_value(false, ctx)
        })
    }

    /// Sets whether or not we should always allow writing to the PTY for this session.
    pub fn set_always_allow_write_to_pty(
        &mut self,
        enabled: bool,
        _terminal_view_id: EntityId,
        _ctx: &mut ModelContext<Self>,
    ) -> Result<()> {
        self.write_to_pty_override = Some(if enabled {
            WriteToPtyPermission::AlwaysAllow
        } else {
            WriteToPtyPermission::AlwaysAsk
        });
        Ok(())
    }

    /// Sets whether or not we should always allow reading files.
    pub fn set_always_allow_read_files(
        &mut self,
        enabled: bool,
        _terminal_view_id: EntityId,
        ctx: &mut ModelContext<Self>,
    ) -> Result<()> {
        self.set_coding_permissions(
            if enabled {
                AgentModeCodingPermissionsType::AlwaysAllowReading
            } else {
                AgentModeCodingPermissionsType::AlwaysAskBeforeReading
            },
            ctx,
        )
    }

    /// Sets permissions that Agent Mode has for coding tasks.
    pub fn set_coding_permissions(
        &mut self,
        permissions: AgentModeCodingPermissionsType,
        ctx: &mut ModelContext<Self>,
    ) -> Result<()> {
        AISettings::handle(ctx).update(ctx, |settings, ctx| {
            settings
                .agent_mode_coding_permissions
                .set_value(permissions, ctx)
                .map(|_| ())?;

            settings
                .should_show_agent_mode_autoread_files_speedbump
                .set_value(false, ctx)
        })
    }

    /// Adds a filepath that Agent Mode can read for coding tasks without additional permissions.
    /// Used in conjunction with [`AgentModeCodingPermissionsType::AllowReadingSpecificFiles`].
    ///
    /// This does not do any validation on the filepath; callers should ensure the filepath is valid.
    pub fn add_filepath_to_code_read_allowlist(
        &mut self,
        filepath: PathBuf,
        ctx: &mut ModelContext<Self>,
    ) -> Result<()> {
        AISettings::handle(ctx).update(ctx, |settings, ctx| {
            let mut allowlist = (*settings.agent_mode_coding_file_read_allowlist).clone();
            if !allowlist.contains(&filepath) {
                allowlist.push(filepath);
                settings
                    .agent_mode_coding_file_read_allowlist
                    .set_value(allowlist, ctx)
                    .map(|_| ())?;
            }
            Ok(())
        })
    }

    /// Counterpart to [`Self::add_filepath_to_code_read_allowlist`].
    pub fn remove_filepath_from_code_read_allowlist(
        &mut self,
        filepath: PathBuf,
        ctx: &mut ModelContext<Self>,
    ) -> Result<()> {
        AISettings::handle(ctx).update(ctx, |settings, ctx| {
            let allowlist = (*settings.agent_mode_coding_file_read_allowlist).clone();
            settings
                .agent_mode_coding_file_read_allowlist
                .set_value(
                    allowlist
                        .into_iter()
                        .filter(|path| *path != filepath)
                        .collect(),
                    ctx,
                )
                .map(|_| ())
        })
    }

    /// Gives Agent Mode temporary access to the provided `files`.
    /// The permissions are scoped to the given conversation.
    pub fn add_temporary_file_read_permissions<P: Into<PathBuf>>(
        &mut self,
        conversation_id: AIConversationId,
        files: impl IntoIterator<Item = P>,
    ) {
        self.temporary_file_permissions
            .entry(conversation_id)
            .or_default()
            .extend(files.into_iter().map(Into::into));
    }

    /// Returns whether the agent can ask the user a question in the given conversation.
    pub fn can_ask_user_question(
        &self,
        conversation_id: &AIConversationId,
        terminal_view_id: Option<EntityId>,
        ctx: &AppContext,
    ) -> bool {
        match self.get_ask_user_question_setting(ctx, terminal_view_id) {
            AskUserQuestionPermission::Never => false,
            AskUserQuestionPermission::AskExceptInAutoApprove
            | AskUserQuestionPermission::Unknown => !BlocklistAIHistoryModel::as_ref(ctx)
                .conversation(conversation_id)
                .is_some_and(|convo| convo.autoexecute_any_action()),
            AskUserQuestionPermission::AlwaysAsk => true,
        }
    }
}

/// warp-cn fork: returns true iff every redirection in `command` writes to
/// `/dev/null` (or is a pure file-descriptor duplication like `2>&1`).
///
/// Strips known-safe redirection patterns from the command string and checks
/// whether any `>` / `<` operator survives. This is intentionally conservative —
/// quoted strings containing literal `>` will be denied (false negative is OK,
/// the model retries without quotes), while novel safe patterns must be added
/// to the strip list explicitly. Used only to gate the
/// `ContainsRedirection` denial when the agent classified the command as
/// `is_read_only`, so a malicious model cannot bypass the check by lying about
/// `is_read_only`: targeting a real file (e.g. `> /etc/passwd`) still leaves
/// a `>` in the residue and is denied.
#[cfg(feature = "direct_llm_backend")]
fn only_dev_null_redirections(command: &str) -> bool {
    let stripped = command
        .replace("&>>/dev/null", "")
        .replace("&> /dev/null", "")
        .replace("&>/dev/null", "")
        .replace(">/dev/null 2>&1", "")
        .replace("> /dev/null 2>&1", "")
        .replace(">>/dev/null", "")
        .replace(">> /dev/null", "")
        .replace("2>>/dev/null", "")
        .replace("2>> /dev/null", "")
        .replace("2>/dev/null", "")
        .replace("2> /dev/null", "")
        .replace(">/dev/null", "")
        .replace("> /dev/null", "")
        .replace("2>&1", "")
        .replace("1>&2", "")
        .replace(">&2", "");
    !stripped.contains('>') && !stripped.contains('<')
}

fn command_for_execution_predicates(command: &str, escape_char: EscapeChar) -> String {
    command_without_leading_env_vars(command, escape_char)
        .filter(|command| !command.is_empty())
        .unwrap_or_else(|| command.to_string())
}

/// Returns `Some(Denied(ProtectedPath))` if any of the given paths are system-protected.
/// Returns `None` if no paths are protected.
fn check_protected_write_paths(paths: &[PathBuf]) -> Option<FileWritePermission> {
    // MCP configs can inject arbitrary context into the agent, so local edits require approval.
    if paths
        .iter()
        .any(|p| mcp_provider_from_file_path(p).is_some())
    {
        Some(FileWritePermission::Denied(
            FileWritePermissionDeniedReason::ProtectedPath,
        ))
    } else {
        None
    }
}

impl Entity for BlocklistAIPermissions {
    type Event = ();
}

impl SingletonEntity for BlocklistAIPermissions {}

/// Returns true iff Agent Mode autonomy features are allowed.
/// Granular permissions still need to be checked for specific autonomy features
/// (e.g. whether a command is auto-executable).
pub(crate) fn is_agent_mode_autonomy_allowed() -> bool {
    plan_policy::is_ai_autonomy_allowed()
}

#[cfg(test)]
#[path = "permissions_tests.rs"]
mod tests;
