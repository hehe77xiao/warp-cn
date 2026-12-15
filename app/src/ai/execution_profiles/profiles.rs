//! Local singleton that owns execution-profile resolution and CRUD.
//!
//! The collection lives in the `agents.execution_profiles` setting; this model
//! is the only writer and keeps no second writable copy. Per-terminal profile
//! overrides are in-memory only and reset to `default` on restart.

use std::collections::HashMap;

use indexmap::IndexMap;
use warp_core::settings::Setting;
use warp_errors::{report_error, report_if_error};
use warpui::{AppContext, Entity, EntityId, ModelContext, SingletonEntity};

use super::{
    AIExecutionProfile, ActionPermission, AskUserQuestionPermission, ExecutionProfileId,
    ExecutionProfilesConfig, RunAgentsPermission, WriteToPtyPermission,
};
use crate::ai::llms::{LLMId, LLMPreferences};
use crate::settings::{AISettings, AgentModeCodingPermissionsType};

#[derive(Debug)]
pub enum AIExecutionProfilesModelEvent {
    /// The persisted collection changed; sessions resolve profiles live.
    ProfilesChanged,
}

pub struct AIExecutionProfilesModel {
    /// Per-terminal profile overrides. In-memory only: restarts return to
    /// `default`, and deleting the overridden profile falls back on resolve.
    session_overrides: HashMap<EntityId, ExecutionProfileId>,
}

impl AIExecutionProfilesModel {
    pub fn new(ctx: &mut ModelContext<Self>) -> Self {
        let mut me = Self::default();
        me.migrate_legacy_scalar_settings(ctx);
        me
    }

    /// One-time migration: when the collection setting was never explicitly
    /// set, synthesize `default` from the frozen scalar permission settings
    /// and the current default model, and write it explicitly so the
    /// collection becomes the single source of truth.
    pub(crate) fn migrate_legacy_scalar_settings(&mut self, ctx: &mut ModelContext<Self>) {
        if AISettings::as_ref(ctx)
            .execution_profiles
            .is_value_explicitly_set()
        {
            return;
        }

        let settings = AISettings::as_ref(ctx);
        let read_files = match *settings.agent_mode_coding_permissions {
            AgentModeCodingPermissionsType::AlwaysAllowReading => ActionPermission::AlwaysAllow,
            AgentModeCodingPermissionsType::AlwaysAskBeforeReading
            | AgentModeCodingPermissionsType::AllowReadingSpecificFiles => {
                ActionPermission::AlwaysAsk
            }
        };
        let base_model = LLMPreferences::as_ref(ctx)
            .get_default_base_model(ctx)
            .id
            .clone();

        let mut profile = AIExecutionProfile {
            name: "Default".to_string(),
            read_files,
            command_allowlist: settings.agent_mode_command_execution_allowlist.clone(),
            command_denylist: settings.agent_mode_command_execution_denylist.clone(),
            directory_allowlist: settings.agent_mode_coding_file_read_allowlist.clone(),
            base_model: Some(base_model),
            ..Default::default()
        };
        profile.is_default_profile = true;

        let default_id = ExecutionProfileId::default_profile();
        let config =
            ExecutionProfilesConfig::from_profiles(IndexMap::from([(default_id.clone(), profile)]));
        let Some(config) = config else {
            report_error!(anyhow::anyhow!(
                "failed to synthesize default execution profile during migration"
            ));
            return;
        };

        report_if_error!(AISettings::handle(ctx).update(ctx, |settings, ctx| {
            settings.execution_profiles.set_value(config, ctx)
        }));
    }

    /// Returns the reserved default-profile ID.
    pub fn default_profile_id() -> ExecutionProfileId {
        ExecutionProfileId::default_profile()
    }

    /// Resolves the active profile for a terminal session: an existing
    /// in-memory session override, else `default`. A deleted override falls
    /// back to `default` without mutating session state.
    pub fn resolve_active_profile<'a>(
        &self,
        config: &'a ExecutionProfilesConfig,
        terminal_view_id: Option<EntityId>,
    ) -> (ExecutionProfileId, &'a AIExecutionProfile) {
        let default = ExecutionProfileId::default_profile();
        let default_profile = config
            .profile(&default)
            .expect("collection validation guarantees a default profile");
        let Some(view_id) = terminal_view_id else {
            return (default, default_profile);
        };
        match self.session_overrides.get(&view_id) {
            Some(id) => config
                .profile(id)
                .map(|profile| (id.clone(), profile))
                .unwrap_or((default, default_profile)),
            None => (default, default_profile),
        }
    }

    /// Returns the active profile ID for a terminal session, falling back to
    /// `default` when the override no longer exists in the collection.
    pub fn active_profile_id(
        &self,
        config: &ExecutionProfilesConfig,
        terminal_view_id: Option<EntityId>,
    ) -> ExecutionProfileId {
        self.resolve_active_profile(config, terminal_view_id).0
    }

    /// Sets the in-memory profile override for a terminal session.
    /// Returns `false` when the profile does not exist.
    pub fn set_session_profile_override(
        &mut self,
        terminal_view_id: EntityId,
        profile_id: &ExecutionProfileId,
        ctx: &AppContext,
    ) -> bool {
        let exists = AISettings::as_ref(ctx)
            .execution_profiles
            .profile(profile_id)
            .is_some();
        if exists {
            self.session_overrides
                .insert(terminal_view_id, profile_id.clone());
        }
        exists
    }

    /// Clears the in-memory profile override for a terminal session.
    pub fn clear_session_profile_override(&mut self, terminal_view_id: EntityId) {
        self.session_overrides.remove(&terminal_view_id);
    }

    /// Creates a new profile cloned from `default`. Returns the new ID.
    pub fn create_profile(&mut self, ctx: &mut ModelContext<Self>) -> Option<ExecutionProfileId> {
        let id = ExecutionProfileId::new();
        let created = self.write_collection(ctx, |config| {
            let default = config
                .profile(&ExecutionProfileId::default_profile())
                .cloned()?;
            config.insert(id.clone(), default);
            Some(())
        });
        created.then_some(id)
    }

    /// Deletes a non-default profile. Sessions using it fall back to
    /// `default` on the next resolve.
    pub fn delete_profile(
        &mut self,
        profile_id: &ExecutionProfileId,
        ctx: &mut ModelContext<Self>,
    ) {
        if profile_id.is_default() {
            return;
        }
        self.write_collection(ctx, |config| {
            config.remove(profile_id)?;
            Some(())
        });
        self.session_overrides.retain(|_, id| id != profile_id);
    }

    /// Applies `edit` to one profile and persists the collection.
    pub fn edit_profile(
        &mut self,
        profile_id: &ExecutionProfileId,
        ctx: &mut ModelContext<Self>,
        edit: impl FnOnce(&mut AIExecutionProfile),
    ) {
        self.write_collection(ctx, |config| {
            let profile = config.profile_mut(profile_id)?;
            edit(profile);
            Some(())
        });
    }

    pub fn set_profile_name(
        &mut self,
        profile_id: &ExecutionProfileId,
        name: String,
        ctx: &mut ModelContext<Self>,
    ) {
        self.edit_profile(profile_id, ctx, |profile| profile.name = name);
    }

    pub fn set_base_model(
        &mut self,
        profile_id: &ExecutionProfileId,
        model: Option<LLMId>,
        ctx: &mut ModelContext<Self>,
    ) {
        self.edit_profile(profile_id, ctx, |profile| profile.base_model = model);
    }

    pub fn set_context_window_limit(
        &mut self,
        profile_id: &ExecutionProfileId,
        limit: Option<u32>,
        ctx: &mut ModelContext<Self>,
    ) {
        self.edit_profile(profile_id, ctx, |profile| {
            profile.context_window_limit = limit
        });
    }

    pub fn set_apply_code_diffs(
        &mut self,
        profile_id: &ExecutionProfileId,
        permission: ActionPermission,
        ctx: &mut ModelContext<Self>,
    ) {
        self.edit_profile(profile_id, ctx, |profile| {
            profile.apply_code_diffs = permission
        });
    }

    pub fn set_read_files(
        &mut self,
        profile_id: &ExecutionProfileId,
        permission: ActionPermission,
        ctx: &mut ModelContext<Self>,
    ) {
        self.edit_profile(profile_id, ctx, |profile| profile.read_files = permission);
    }

    pub fn set_execute_commands(
        &mut self,
        profile_id: &ExecutionProfileId,
        permission: ActionPermission,
        ctx: &mut ModelContext<Self>,
    ) {
        self.edit_profile(profile_id, ctx, |profile| {
            profile.execute_commands = permission
        });
    }

    pub fn set_write_to_pty(
        &mut self,
        profile_id: &ExecutionProfileId,
        permission: WriteToPtyPermission,
        ctx: &mut ModelContext<Self>,
    ) {
        self.edit_profile(profile_id, ctx, |profile| profile.write_to_pty = permission);
    }

    pub fn set_mcp_permissions(
        &mut self,
        profile_id: &ExecutionProfileId,
        permission: ActionPermission,
        ctx: &mut ModelContext<Self>,
    ) {
        self.edit_profile(profile_id, ctx, |profile| {
            profile.mcp_permissions = permission
        });
    }

    pub fn set_ask_user_question(
        &mut self,
        profile_id: &ExecutionProfileId,
        permission: AskUserQuestionPermission,
        ctx: &mut ModelContext<Self>,
    ) {
        self.edit_profile(profile_id, ctx, |profile| {
            profile.ask_user_question = permission
        });
    }

    pub fn set_run_agents(
        &mut self,
        profile_id: &ExecutionProfileId,
        permission: RunAgentsPermission,
        ctx: &mut ModelContext<Self>,
    ) {
        self.edit_profile(profile_id, ctx, |profile| profile.run_agents = permission);
    }

    pub fn add_to_command_allowlist(
        &mut self,
        profile_id: &ExecutionProfileId,
        command: crate::settings::AgentModeCommandExecutionPredicate,
        ctx: &mut ModelContext<Self>,
    ) {
        self.edit_profile(profile_id, ctx, |profile| {
            if !profile.command_allowlist.contains(&command) {
                profile.command_allowlist.push(command);
            }
        });
    }

    pub fn remove_from_command_allowlist(
        &mut self,
        profile_id: &ExecutionProfileId,
        command: &crate::settings::AgentModeCommandExecutionPredicate,
        ctx: &mut ModelContext<Self>,
    ) {
        self.edit_profile(profile_id, ctx, |profile| {
            profile.command_allowlist.retain(|item| item != command);
        });
    }

    pub fn add_to_command_denylist(
        &mut self,
        profile_id: &ExecutionProfileId,
        command: crate::settings::AgentModeCommandExecutionPredicate,
        ctx: &mut ModelContext<Self>,
    ) {
        self.edit_profile(profile_id, ctx, |profile| {
            if !profile.command_denylist.contains(&command) {
                profile.command_denylist.push(command);
            }
        });
    }

    pub fn remove_from_command_denylist(
        &mut self,
        profile_id: &ExecutionProfileId,
        command: &crate::settings::AgentModeCommandExecutionPredicate,
        ctx: &mut ModelContext<Self>,
    ) {
        self.edit_profile(profile_id, ctx, |profile| {
            profile.command_denylist.retain(|item| item != command);
        });
    }

    pub fn add_to_directory_allowlist(
        &mut self,
        profile_id: &ExecutionProfileId,
        directory: std::path::PathBuf,
        ctx: &mut ModelContext<Self>,
    ) {
        self.edit_profile(profile_id, ctx, |profile| {
            if !profile.directory_allowlist.contains(&directory) {
                profile.directory_allowlist.push(directory);
            }
        });
    }

    pub fn remove_from_directory_allowlist(
        &mut self,
        profile_id: &ExecutionProfileId,
        directory: &std::path::PathBuf,
        ctx: &mut ModelContext<Self>,
    ) {
        self.edit_profile(profile_id, ctx, |profile| {
            profile.directory_allowlist.retain(|item| item != directory);
        });
    }

    /// Runs `edit` against a cloned collection and persists it when the edit
    /// reports a change. Returns whether the collection was written.
    fn write_collection(
        &mut self,
        ctx: &mut ModelContext<Self>,
        edit: impl FnOnce(&mut ExecutionProfilesConfig) -> Option<()>,
    ) -> bool {
        let mut changed = false;
        AISettings::handle(ctx).update(ctx, |settings, ctx| {
            let mut config = settings.execution_profiles.value().clone();
            if edit(&mut config).is_some() {
                changed = settings.execution_profiles.set_value(config, ctx).is_ok();
            }
        });
        if changed {
            ctx.emit(AIExecutionProfilesModelEvent::ProfilesChanged);
        }
        changed
    }
}

impl Default for AIExecutionProfilesModel {
    fn default() -> Self {
        Self {
            session_overrides: HashMap::new(),
        }
    }
}

impl Entity for AIExecutionProfilesModel {
    type Event = AIExecutionProfilesModelEvent;
}

impl SingletonEntity for AIExecutionProfilesModel {}

#[cfg(test)]
#[path = "profiles_tests.rs"]
mod tests;
