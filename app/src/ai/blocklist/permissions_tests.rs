use std::path::PathBuf;

use warp_core::execution_mode::ExecutionMode;
use warp_core::settings::Setting as _;
use warp_util::path::EscapeChar;
use warpui::{App, EntityId, ModelHandle, SingletonEntity};

use super::{BlocklistAIHistoryModel, BlocklistAIPermissions};
use crate::ai::active_agent_views_model::ActiveAgentViewsModel;
use crate::ai::agent::conversation::AIConversationId;
use crate::ai::blocklist::CommandExecutionPermissionAllowedReason;
use crate::ai::blocklist::permissions::{
    ActionPermission, CommandExecutionPermission, CommandExecutionPermissionDeniedReason,
    FileReadPermission, FileReadPermissionAllowedReason, FileReadPermissionDeniedReason,
    FileWritePermission, FileWritePermissionAllowedReason, FileWritePermissionDeniedReason,
    WriteToPtyPermission,
};
use crate::ai::mcp::templatable_manager::TemplatableMCPServerManager;
use crate::auth::AuthStateProvider;
use crate::network::NetworkStatus;
use crate::settings::{AISettings, AgentModeCommandExecutionPredicate, PrivacySettings};
use crate::terminal::cli_agent_sessions::CLIAgentSessionsModel;
use crate::test_util::settings::initialize_settings_for_tests_with_mode;
use crate::workspaces::user_workspaces::UserWorkspaces;
use crate::{AgentNotificationsModel, GlobalResourceHandles, GlobalResourceHandlesProvider};

struct PermissionsTestState {
    convo_id: AIConversationId,
    permissions: ModelHandle<BlocklistAIPermissions>,
    history: ModelHandle<BlocklistAIHistoryModel>,
    terminal_view_id: EntityId,
    user_workspaces: ModelHandle<UserWorkspaces>,
}

fn initialize_permissions_test(app: &mut App) -> PermissionsTestState {
    initialize_permissions_test_with_mode(app, ExecutionMode::App, false)
}

fn initialize_permissions_test_sandboxed(app: &mut App) -> PermissionsTestState {
    initialize_permissions_test_with_mode(app, ExecutionMode::Sdk, true)
}

fn initialize_permissions_test_with_mode(
    app: &mut App,
    mode: ExecutionMode,
    is_sandboxed: bool,
) -> PermissionsTestState {
    initialize_settings_for_tests_with_mode(app, mode, is_sandboxed);
    let global_resource_handles = GlobalResourceHandles::mock(app);
    app.add_singleton_model(|_| GlobalResourceHandlesProvider::new(global_resource_handles));
    let history = app.add_singleton_model(|_| BlocklistAIHistoryModel::new(vec![], vec![], &[]));
    app.add_singleton_model(|_| CLIAgentSessionsModel::new());
    app.add_singleton_model(|_| ActiveAgentViewsModel::new());
    app.add_singleton_model(AgentNotificationsModel::new);
    let permissions = app.add_singleton_model(BlocklistAIPermissions::new);
    let terminal_view_id = EntityId::new();
    app.add_singleton_model(|_| AuthStateProvider::new_for_test());
    app.add_singleton_model(|_| NetworkStatus::new());
    app.add_singleton_model(|_| TemplatableMCPServerManager::default());
    app.add_singleton_model(PrivacySettings::mock);
    let user_workspaces = app.add_singleton_model(UserWorkspaces::default_mock);
    // LLMPreferences subscribes to UserWorkspaces, and the profiles model
    // subscribes to neither but migrates using LLMPreferences at construction.
    app.add_singleton_model(crate::ai::llms::LLMPreferences::new);
    app.add_singleton_model(crate::ai::execution_profiles::AIExecutionProfilesModel::new);

    let conversation_id = history.update(app, |history_model, ctx| {
        history_model.start_new_conversation(terminal_view_id, false, false, false, ctx)
    });

    PermissionsTestState {
        convo_id: conversation_id,
        permissions,
        history,
        terminal_view_id,
        user_workspaces,
    }
}

#[test]
fn test_can_read_files_empty_paths() {
    App::test((), |mut app| async move {
        let PermissionsTestState {
            convo_id,
            permissions,
            terminal_view_id,
            ..
        } = initialize_permissions_test(&mut app);

        permissions.read(&app, |model, ctx| {
            let result = model.can_read_files_with_conversation(
                &convo_id,
                vec![],
                Some(terminal_view_id),
                ctx,
            );
            assert!(result.is_allowed());
            assert!(matches!(
                result,
                FileReadPermission::Allowed(FileReadPermissionAllowedReason::ExplicitlyAllowlisted)
            ));
        });
    })
}

#[test]
fn test_can_read_files_local_allowlist() {
    App::test((), |mut app| async move {
        let PermissionsTestState {
            convo_id,
            permissions,
            terminal_view_id,
            ..
        } = initialize_permissions_test(&mut app);

        permissions.update(&mut app, |model, ctx| {
            model.add_filepath_to_code_read_allowlist(PathBuf::from("/allowed"), None, ctx);
        });

        permissions.read(&app, |model, ctx| {
            let allowed = model.can_read_files_with_conversation(
                &convo_id,
                vec![PathBuf::from("/allowed/file.txt")],
                Some(terminal_view_id),
                ctx,
            );
            assert!(matches!(
                allowed,
                FileReadPermission::Allowed(FileReadPermissionAllowedReason::ExplicitlyAllowlisted)
            ));

            let denied = model.can_read_files_with_conversation(
                &convo_id,
                vec![PathBuf::from("/denied/file.txt")],
                Some(terminal_view_id),
                ctx,
            );
            assert!(matches!(
                denied,
                FileReadPermission::Denied(FileReadPermissionDeniedReason::AlwaysAskEnabled)
            ));
        });
    })
}

#[test]
fn test_can_write_files_mcp_config_always_denied() {
    App::test((), |mut app| async move {
        let PermissionsTestState {
            terminal_view_id,
            convo_id,
            permissions,
            ..
        } = initialize_permissions_test(&mut app);

        let mcp_config_paths = vec![
            PathBuf::from("/project/.mcp.json"),
            PathBuf::from("/project/.warp/.mcp.json"),
            PathBuf::from("/project/.codex/config.toml"),
        ];

        for path in mcp_config_paths {
            permissions.read(&app, |model, ctx| {
                let result = model.can_write_files(
                    &convo_id,
                    std::slice::from_ref(&path),
                    Some(terminal_view_id),
                    ctx,
                );
                assert!(
                    !result.is_allowed(),
                    "expected MCP config path {path:?} to be denied"
                );
                assert!(
                    matches!(
                        result,
                        FileWritePermission::Denied(FileWritePermissionDeniedReason::ProtectedPath)
                    ),
                    "expected ProtectedPath denial for {path:?}, got {result:?}"
                );
            });
        }
    })
}

#[test]
fn sandboxed_auto_approve_allows_mcp_config_writes() {
    App::test((), |mut app| async move {
        let state = initialize_permissions_test_sandboxed(&mut app);
        state.history.update(&mut app, |history, ctx| {
            history.toggle_autoexecute_override(&state.convo_id, state.terminal_view_id, ctx);
        });

        state.permissions.read(&app, |permissions, ctx| {
            let result = permissions.can_write_files(
                &state.convo_id,
                &[PathBuf::from("/project/.warp/.mcp.json")],
                Some(state.terminal_view_id),
                ctx,
            );
            assert!(
                matches!(
                    result,
                    FileWritePermission::Allowed(FileWritePermissionAllowedReason::RunToCompletion)
                ),
                "expected sandboxed auto-approval, got {result:?}"
            );
        });
    })
}

#[test]
fn local_app_auto_approve_requires_mcp_config_approval() {
    App::test((), |mut app| async move {
        let state = initialize_permissions_test(&mut app);
        state.history.update(&mut app, |history, ctx| {
            history.toggle_autoexecute_override(&state.convo_id, state.terminal_view_id, ctx);
        });

        state.permissions.read(&app, |permissions, ctx| {
            let result = permissions.can_write_files(
                &state.convo_id,
                &[PathBuf::from("/project/.warp/.mcp.json")],
                Some(state.terminal_view_id),
                ctx,
            );
            assert!(
                matches!(
                    result,
                    FileWritePermission::Denied(FileWritePermissionDeniedReason::ProtectedPath)
                ),
                "expected local app path protection, got {result:?}"
            );
        });
    })
}

#[test]
fn local_cli_auto_approve_requires_mcp_config_approval() {
    App::test((), |mut app| async move {
        let state = initialize_permissions_test_with_mode(&mut app, ExecutionMode::Sdk, false);
        state.history.update(&mut app, |history, ctx| {
            history.toggle_autoexecute_override(&state.convo_id, state.terminal_view_id, ctx);
        });

        state.permissions.read(&app, |permissions, ctx| {
            let result = permissions.can_write_files(
                &state.convo_id,
                &[PathBuf::from("/project/.warp/.mcp.json")],
                Some(state.terminal_view_id),
                ctx,
            );
            assert!(
                matches!(
                    result,
                    FileWritePermission::Denied(FileWritePermissionDeniedReason::ProtectedPath)
                ),
                "expected local CLI path protection, got {result:?}"
            );
        });
    })
}

// warp-cn fork: the workspace AlwaysAsk override is coerced to AgentDecides
// under `direct_llm_backend`, so this upstream expectation
// (Denied(AlwaysAskEnabled)) no longer holds for that build. Covered by
// `test_direct_backend_coerces_always_ask_to_agent_decides`.
#[test]
fn test_can_autoexecute_command_denylist_precedence() {
    App::test((), |mut app| async move {
        let PermissionsTestState {
            convo_id,
            permissions,
            terminal_view_id,
            ..
        } = initialize_permissions_test(&mut app);

        permissions.update(&mut app, |model, ctx| {
            model.add_command_to_autoexecution_denylist(
                AgentModeCommandExecutionPredicate::new_regex("rm .*").unwrap(),
                None,
                ctx,
            );
        });
        permissions.read(&app, |model, ctx| {
            let result = model.can_autoexecute_command(
                &convo_id,
                "rm file.txt",
                EscapeChar::Backslash,
                false,
                None,
                Some(terminal_view_id),
                ctx,
            );
            assert!(!result.is_allowed());
            assert!(matches!(
                result,
                CommandExecutionPermission::Denied(
                    CommandExecutionPermissionDeniedReason::ExplicitlyDenylisted
                )
            ));
        });
    })
}

#[cfg_attr(
    feature = "direct_llm_backend",
    ignore = "see fork-specific coercion test"
)]
#[test]
fn test_can_autoexecute_command_denylist_matches_env_prefixed_commands() {
    App::test((), |mut app| async move {
        let PermissionsTestState {
            convo_id,
            permissions,
            terminal_view_id,
            ..
        } = initialize_permissions_test(&mut app);

        permissions.update(&mut app, |model, ctx| {
            model.add_command_to_autoexecution_denylist(
                AgentModeCommandExecutionPredicate::new_regex("rm .*").unwrap(),
                None,
                ctx,
            );
            model.add_command_to_autoexecution_allowlist(
                AgentModeCommandExecutionPredicate::new_regex("git .*").unwrap(),
                None,
                ctx,
            );
        });

        for command in [
            "X=1 rm file.txt",
            "echo ok && X=1 rm file.txt",
            "echo $(X=1 rm file.txt)",
        ] {
            permissions.read(&app, |model, ctx| {
                let result = model.can_autoexecute_command(
                    &convo_id,
                    command,
                    EscapeChar::Backslash,
                    false,
                    None,
                    Some(terminal_view_id),
                    ctx,
                );
                assert!(
                    matches!(
                        result,
                        CommandExecutionPermission::Denied(
                            CommandExecutionPermissionDeniedReason::ExplicitlyDenylisted
                        )
                    ),
                    "{command:?} should be denied by the rm denylist, got {result:?}"
                );
            });
        }

        permissions.read(&app, |model, ctx| {
            let result = model.can_autoexecute_command(
                &convo_id,
                "X=1 git status",
                EscapeChar::Backslash,
                false,
                None,
                Some(terminal_view_id),
                ctx,
            );
            assert!(matches!(
                result,
                CommandExecutionPermission::Allowed(
                    CommandExecutionPermissionAllowedReason::ExplicitlyAllowlisted
                )
            ));
        });
    })
}

// warp-cn fork: under `direct_llm_backend` the AlwaysAsk setting is coerced
// to AgentDecides, so the non-matching command here is
// denied with reason `AgentDecided`, not `AlwaysAskEnabled`. The allowlist
// precedence itself still holds; the fork-specific coercion test pins the
// AlwaysAsk → AgentDecides semantics.
#[cfg_attr(
    feature = "direct_llm_backend",
    ignore = "see fork-specific coercion test"
)]
#[test]
fn test_can_autoexecute_command_allowlist_precedence() {
    App::test((), |mut app| async move {
        let PermissionsTestState {
            convo_id,
            permissions,
            terminal_view_id,
            ..
        } = initialize_permissions_test(&mut app);

        permissions.update(&mut app, |model, ctx| {
            model.add_command_to_autoexecution_allowlist(
                AgentModeCommandExecutionPredicate::new_regex("ls .*").unwrap(),
                None,
                ctx,
            );
        });
        permissions.read(&app, |model, ctx| {
            // Commands outside the local allowlist still require confirmation.
            let result = model.can_autoexecute_command(
                &convo_id,
                "git status",
                EscapeChar::Backslash,
                false,
                None,
                Some(terminal_view_id),
                ctx,
            );
            assert!(!result.is_allowed());
            assert!(matches!(
                result,
                CommandExecutionPermission::Denied(
                    CommandExecutionPermissionDeniedReason::AlwaysAskEnabled
                )
            ));

            // Allowlisted commands can run without confirmation.
            let result = model.can_autoexecute_command(
                &convo_id,
                "ls -l",
                EscapeChar::Backslash,
                false,
                None,
                Some(terminal_view_id),
                ctx,
            );
            assert!(result.is_allowed());
            assert!(matches!(
                result,
                CommandExecutionPermission::Allowed(
                    CommandExecutionPermissionAllowedReason::ExplicitlyAllowlisted
                )
            ));

            let result = model.can_autoexecute_command(
                &convo_id,
                "PATH=/tmp ls -l",
                EscapeChar::Backslash,
                false,
                None,
                Some(terminal_view_id),
                ctx,
            );
            assert!(
                matches!(
                    result,
                    CommandExecutionPermission::Denied(
                        CommandExecutionPermissionDeniedReason::AlwaysAskEnabled
                    )
                ),
                "env-prefixed commands should not be normalized for allowlist matching"
            );
        });
    })
}

#[test]
fn test_can_autoexecute_command_auto_approve_bypasses_user_denylist() {
    App::test((), |mut app| async move {
        let PermissionsTestState {
            convo_id,
            permissions,
            history,
            terminal_view_id,
            ..
        } = initialize_permissions_test(&mut app);

        permissions.update(&mut app, |model, ctx| {
            model.add_command_to_autoexecution_denylist(
                AgentModeCommandExecutionPredicate::new_regex("rm .*").unwrap(),
                None,
                ctx,
            );
        });
        // Enable auto-approve for this conversation.
        history.update(&mut app, |history, ctx| {
            history.toggle_autoexecute_override(&convo_id, terminal_view_id, ctx);
        });

        permissions.read(&app, |model, ctx| {
            let user_denylisted = model.can_autoexecute_command(
                &convo_id,
                "rm important.txt",
                EscapeChar::Backslash,
                false,
                None,
                Some(terminal_view_id),
                ctx,
            );
            assert!(matches!(
                user_denylisted,
                CommandExecutionPermission::Allowed(
                    CommandExecutionPermissionAllowedReason::RunToCompletion
                )
            ));
        });
    })
}

#[test]
fn test_can_autoexecute_command_auto_approve_respects_local_denylist_when_bypass_disabled() {
    App::test((), |mut app| async move {
        let PermissionsTestState {
            convo_id,
            permissions,
            history,
            terminal_view_id,
            ..
        } = initialize_permissions_test(&mut app);

        permissions.update(&mut app, |model, ctx| {
            model.add_command_to_autoexecution_denylist(
                AgentModeCommandExecutionPredicate::new_regex("rm .*").unwrap(),
                None,
                ctx,
            );
        });
        app.update(|ctx| {
            AISettings::handle(ctx).update(ctx, |settings, ctx| {
                settings
                    .auto_approve_bypasses_command_denylist
                    .set_value(false, ctx)
                    .expect("setting should update");
            });
        });
        history.update(&mut app, |history, ctx| {
            history.toggle_autoexecute_override(&convo_id, terminal_view_id, ctx);
        });

        permissions.read(&app, |model, ctx| {
            let denied = model.can_autoexecute_command(
                &convo_id,
                "rm important.txt",
                EscapeChar::Backslash,
                false,
                None,
                Some(terminal_view_id),
                ctx,
            );
            assert!(matches!(
                denied,
                CommandExecutionPermission::Denied(
                    CommandExecutionPermissionDeniedReason::ExplicitlyDenylisted
                )
            ));

            let allowed = model.can_autoexecute_command(
                &convo_id,
                "echo hello",
                EscapeChar::Backslash,
                false,
                None,
                Some(terminal_view_id),
                ctx,
            );
            assert!(matches!(
                allowed,
                CommandExecutionPermission::Allowed(
                    CommandExecutionPermissionAllowedReason::RunToCompletion
                )
            ));
        });
    })
}

#[test]
fn test_can_autoexecute_command_auto_approve_allows_non_denylisted() {
    App::test((), |mut app| async move {
        let PermissionsTestState {
            convo_id,
            permissions,
            history,
            terminal_view_id,
            ..
        } = initialize_permissions_test(&mut app);

        // Enable auto-approve for the conversation.
        history.update(&mut app, |history, ctx| {
            history.toggle_autoexecute_override(&convo_id, terminal_view_id, ctx);
        });

        // Auto-approve should still allow commands that are not denylisted.
        permissions.read(&app, |model, ctx| {
            let result = model.can_autoexecute_command(
                &convo_id,
                "echo hello",
                EscapeChar::Backslash,
                true,        // read-only command
                Some(false), // not risky
                Some(terminal_view_id),
                ctx,
            );
            assert!(result.is_allowed());
            assert!(matches!(
                result,
                CommandExecutionPermission::Allowed(
                    CommandExecutionPermissionAllowedReason::RunToCompletion
                )
            ));
        });
    })
}

#[cfg_attr(feature = "direct_llm_backend", ignore = "see fork-specific coercion")]
#[test]
fn test_can_write_to_pty() {
    App::test((), |mut app| async move {
        let PermissionsTestState {
            convo_id,
            permissions,
            terminal_view_id,
            ..
        } = initialize_permissions_test(&mut app);

        permissions.update(&mut app, |model, ctx| {
            model.set_always_allow_write_to_pty(true, terminal_view_id, ctx);
        });

        permissions.read(&app, |model, ctx| {
            let result = model.can_write_to_pty(&convo_id, Some(terminal_view_id), ctx);
            assert_eq!(result, WriteToPtyPermission::AlwaysAllow);
        });

        permissions.update(&mut app, |model, ctx| {
            model.set_always_allow_write_to_pty(false, terminal_view_id, ctx);
        });

        permissions.read(&app, |model, ctx| {
            let result = model.can_write_to_pty(&convo_id, Some(terminal_view_id), ctx);
            assert_eq!(result, WriteToPtyPermission::AlwaysAsk);
        });
    })
}

#[test]
fn sandboxed_auto_approve_allows_read_and_write_files() {
    App::test((), |mut app| async move {
        let state = initialize_permissions_test_sandboxed(&mut app);
        state.history.update(&mut app, |history, ctx| {
            history.toggle_autoexecute_override(&state.convo_id, state.terminal_view_id, ctx);
        });

        state.permissions.read(&app, |model, ctx| {
            let write =
                model.can_write_files(&state.convo_id, &[], Some(state.terminal_view_id), ctx);
            assert!(matches!(
                write,
                FileWritePermission::Allowed(FileWritePermissionAllowedReason::RunToCompletion)
            ));

            let read = model.can_read_files_with_conversation(
                &state.convo_id,
                vec![PathBuf::from("/test/file.txt")],
                Some(state.terminal_view_id),
                ctx,
            );
            assert!(matches!(
                read,
                FileReadPermission::Allowed(FileReadPermissionAllowedReason::RunToCompletion)
            ));
        });
    })
}

#[test]
fn test_empty_org_denylist_allows_user_entries() {
    App::test((), |mut app| async move {
        let PermissionsTestState {
            convo_id,
            permissions,
            terminal_view_id,
            ..
        } = initialize_permissions_test(&mut app);

        permissions.update(&mut app, |model, ctx| {
            model.add_command_to_autoexecution_denylist(
                AgentModeCommandExecutionPredicate::new_regex("rm .*").unwrap(),
                None,
                ctx,
            );
        });

        permissions.read(&app, |model, ctx| {
            let result = model.can_autoexecute_command(
                &convo_id,
                "rm file.txt",
                EscapeChar::Backslash,
                false,
                None,
                Some(terminal_view_id),
                ctx,
            );
            assert!(!result.is_allowed(), "user denylist entry should be active");
        });
    })
}

#[test]
fn test_denylist_matches_multiline_commands() {
    App::test((), |mut app| async move {
        let PermissionsTestState {
            convo_id,
            permissions,
            terminal_view_id,
            ..
        } = initialize_permissions_test(&mut app);

        permissions.update(&mut app, |model, ctx| {
            model.add_command_to_autoexecution_denylist(
                AgentModeCommandExecutionPredicate::new_regex("rm .*").unwrap(),
                None,
                ctx,
            );
        });

        // Single-line rm command should be denied
        permissions.read(&app, |model, ctx| {
            let result = model.can_autoexecute_command(
                &convo_id,
                "rm file.txt",
                EscapeChar::Backslash,
                false,
                None,
                Some(terminal_view_id),
                ctx,
            );
            assert!(!result.is_allowed());
            assert!(matches!(
                result,
                CommandExecutionPermission::Denied(
                    CommandExecutionPermissionDeniedReason::ExplicitlyDenylisted
                )
            ));
        });

        // Multiline rm command with backslash continuations should also be denied (POSIX)
        permissions.read(&app, |model, ctx| {
            let result = model.can_autoexecute_command(
                &convo_id,
                "rm file1.txt \\\nfile2.txt \\\nfile3.txt",
                EscapeChar::Backslash,
                false,
                None,
                Some(terminal_view_id),
                ctx,
            );
            assert!(
                !result.is_allowed(),
                "multiline rm command should be denied by denylist"
            );
            assert!(matches!(
                result,
                CommandExecutionPermission::Denied(
                    CommandExecutionPermissionDeniedReason::ExplicitlyDenylisted
                )
            ));
        });

        // Env-prefixed multiline rm command should also be denied after normalization.
        permissions.read(&app, |model, ctx| {
            let result = model.can_autoexecute_command(
                &convo_id,
                "X=1 rm file1.txt \\\nfile2.txt \\\nfile3.txt",
                EscapeChar::Backslash,
                false,
                None,
                Some(terminal_view_id),
                ctx,
            );
            assert!(
                !result.is_allowed(),
                "env-prefixed multiline rm command should be denied by denylist"
            );
            assert!(matches!(
                result,
                CommandExecutionPermission::Denied(
                    CommandExecutionPermissionDeniedReason::ExplicitlyDenylisted
                )
            ));
        });

        // Multiline rm command with backtick continuations should also be denied (PowerShell)
        permissions.read(&app, |model, ctx| {
            let result = model.can_autoexecute_command(
                &convo_id,
                "rm file1.txt `\nfile2.txt `\nfile3.txt",
                EscapeChar::Backtick,
                false,
                None,
                Some(terminal_view_id),
                ctx,
            );
            assert!(
                !result.is_allowed(),
                "multiline rm command with backtick continuations should be denied by denylist"
            );
            assert!(matches!(
                result,
                CommandExecutionPermission::Denied(
                    CommandExecutionPermissionDeniedReason::ExplicitlyDenylisted
                )
            ));
        });
    })
}

/// warp-cn fork: reproduces the v4-flash batch from the direct_llm_backend
/// `/plan` session — every command was correctly classified `read_only`
/// by the model but a subset still got ⊘ in the UI. Pinning the exact
/// command strings + the exact `(is_read_only=true, is_risky=None)` mapping
/// our adapter emits, against the *unmodified* default settings, lets us
/// regression-test the gate without restarting the bundle each time.
#[cfg(feature = "direct_llm_backend")]
#[test]
fn test_direct_backend_v4_flash_read_only_batch_under_default_settings() {
    App::test((), |mut app| async move {
        let PermissionsTestState {
            convo_id,
            permissions,
            terminal_view_id,
            ..
        } = initialize_permissions_test(&mut app);

        // Real `cd <abs> && <cmd>` strings v4-flash emitted, sampled from
        // both the ✓ and the ⊘ buckets in the user's screenshot trio.
        let cmds = [
            // Plain — these should always pass on `is_read_only=true`.
            "cd /Users/liji/warp && ls -la",
            "cd /Users/liji/warp && ls app/src/",
            "cd /Users/liji/warp && git log --oneline -15",
            "cd /Users/liji/warp && cat rust-toolchain.toml",
            "cd /Users/liji/warp && wc -l Cargo.toml",
            // Pipe — no redirection, just `|`.
            "cd /Users/liji/warp && ls crates/ | sort",
            "cd /Users/liji/warp && ls crates/ | wc -l && ls crates/ | sort",
            // /dev/null silenced stderr — covered by the
            // `only_dev_null_redirections` carve-out in permissions.rs.
            "cd /Users/liji/warp && cat app/src/features.rs 2>/dev/null | head -80",
            "cd /Users/liji/warp && ls -la docs/ 2>/dev/null; ls scripts/ 2>/dev/null",
            "cd /Users/liji/warp && git remote -v 2>/dev/null",
            r#"cd /Users/liji/warp && cat rust-toolchain.toml 2>/dev/null || echo "not found""#,
        ];

        permissions.read(&app, |model, ctx| {
            for cmd in cmds {
                let result = model.can_autoexecute_command(
                    &convo_id,
                    cmd,
                    EscapeChar::Backslash,
                    /* is_read_only = */ true,
                    /* is_risky    = */ None, // matches our adapter's mapping
                    Some(terminal_view_id),
                    ctx,
                );
                assert!(
                    result.is_allowed(),
                    "expected ALLOW for read-only cmd `{cmd}`, got {result:?}",
                );
            }
        });
    })
}

/// warp-cn fork: pin the exact ⊘ batch from screenshot #31 (v4-flash
/// session timestamp 11:46:34Z). All 7 commands are read_only with
/// pipes / `2>/dev/null` / `$()` substitutions and were rejected by
/// the runtime client. If this test PASSES, the gating code is
/// correct and the runtime ⊘ comes from a state outside the gate
/// (conversation autoexecute_override flip or stale cached settings). If it
/// FAILS, we have an actual logic bug
/// in `decompose_command` / `only_dev_null_redirections` /
/// `contains_redirection` reporting and need to fix it here.
#[cfg(feature = "direct_llm_backend")]
#[test]
fn test_direct_backend_screenshot31_pipe_and_dev_null_batch() {
    App::test((), |mut app| async move {
        let PermissionsTestState {
            convo_id,
            permissions,
            terminal_view_id,
            ..
        } = initialize_permissions_test(&mut app);

        let cmds = [
            // Plain pipes, NO redirection.
            "find . -name \"*.rs\" -not -path \"*/target/*\" -not -path \"*/node_modules/*\" | wc -l",
            "ls -la app/src/ai/ | head -30",
            // Single command + 2>/dev/null silenced stderr.
            "git log --oneline -20 2>/dev/null",
            "git rev-list --count HEAD 2>/dev/null",
            // 2>/dev/null + ; separator + pipe.
            "cat specs/specs_list.txt 2>/dev/null; ls specs/ | wc -l",
            // $() substitution + 2>/dev/null inside + 2>/dev/null outside + pipe.
            r#"wc -l $(find . -name "Cargo.toml" -not -path "*/target/*" -not -path "*/node_modules/*") 2>/dev/null | tail -5"#,
            // $() with -not -path globs (the in-progress yellow one from screenshot).
            r#"wc -l $(find . -name "*.rs" -path "*/src/*" -not -path "*/target/*" -not -path "*/node_modules/*" -not -path "*/venv/*" 2>/dev/null) | tail -5"#,
        ];

        permissions.read(&app, |model, ctx| {
            let mut failures = Vec::new();
            for cmd in cmds {
                let result = model.can_autoexecute_command(
                    &convo_id,
                    cmd,
                    EscapeChar::Backslash,
                    /* is_read_only = */ true,
                    /* is_risky    = */ None,
                    Some(terminal_view_id),
                    ctx,
                );
                if !result.is_allowed() {
                    failures.push(format!("{cmd:?} → {result:?}"));
                }
            }
            assert!(
                failures.is_empty(),
                "expected ALLOW for every screenshot-#31 command but got:\n{}",
                failures.join("\n"),
            );
        });
    })
}

/// warp-cn fork: even when an `AlwaysAsk` setting is persisted,
/// `direct_llm_backend`
/// must coerce it to `AgentDecides` so the user's own-LLM agent loop
/// isn't trapped on every read-only inspection. Without the coercion,
/// the v4-flash session reproduces the exact ⊘ pattern from the
/// screenshot trio: identical commands flip pass→deny across turns
/// because nothing in the agent path can satisfy the popup.
#[cfg(feature = "direct_llm_backend")]
#[test]
fn test_direct_backend_coerces_always_ask_to_agent_decides() {
    App::test((), |mut app| async move {
        let PermissionsTestState {
            convo_id,
            permissions,
            user_workspaces,
            terminal_view_id,
            ..
        } = initialize_permissions_test(&mut app);

        // Simulate the offending state: workspace forces AlwaysAsk.
        user_workspaces.update(&mut app, |model, ctx| {
            model.setup_test_workspace(ctx);
            model.update_ai_autonomy_settings(
                |settings| {
                    settings.execute_commands_setting = Some(ActionPermission::AlwaysAsk);
                },
                ctx,
            );
        });

        permissions.read(&app, |model, ctx| {
            let result = model.can_autoexecute_command(
                &convo_id,
                "cd /Users/liji/warp && ls app/src/",
                EscapeChar::Backslash,
                /* is_read_only = */ true,
                /* is_risky    = */ None,
                Some(terminal_view_id),
                ctx,
            );
            assert!(
                result.is_allowed(),
                "with direct_llm_backend, AlwaysAsk should be coerced to \
                 AgentDecides for read-only commands; got {result:?}",
            );
        });
    })
}

#[test]
fn test_profile_execute_commands_allowlist_is_used_when_policy_silent() {
    App::test((), |mut app| async move {
        let PermissionsTestState {
            convo_id,
            permissions,
            terminal_view_id,
            ..
        } = initialize_permissions_test(&mut app);

        crate::ai::execution_profiles::AIExecutionProfilesModel::handle(&app).update(
            &mut app,
            |profiles, ctx| {
                profiles.add_to_command_allowlist(
                    &crate::ai::execution_profiles::ExecutionProfileId::default_profile(),
                    AgentModeCommandExecutionPredicate::new_regex("cargo test").unwrap(),
                    ctx,
                );
            },
        );

        permissions.read(&app, |model, ctx| {
            let setting = model.get_execute_commands_setting(Some(terminal_view_id), ctx);
            assert_eq!(setting, ActionPermission::AlwaysAsk);
            let allowlist = model.get_execute_commands_allowlist(Some(terminal_view_id), ctx);
            assert!(allowlist.iter().any(|item| item.matches("cargo test")));
        });
    })
}

#[test]
fn test_merge_matrix_policy_profile_fallback() {
    use super::{merge_action_permission, merge_allowlist, merge_denylists};

    let pred = |regex: &str| AgentModeCommandExecutionPredicate::new_regex(regex).unwrap();

    // Policy wins over profile.
    assert_eq!(
        merge_action_permission(
            Some(ActionPermission::AlwaysAsk),
            ActionPermission::AlwaysAllow,
            ActionPermission::AgentDecides
        ),
        ActionPermission::AlwaysAsk
    );
    // Profile applies when policy is silent.
    assert_eq!(
        merge_action_permission(
            None,
            ActionPermission::AlwaysAllow,
            ActionPermission::AlwaysAsk
        ),
        ActionPermission::AlwaysAllow
    );
    // Unknown profile values fall back.
    assert_eq!(
        merge_action_permission(None, ActionPermission::Unknown, ActionPermission::AlwaysAsk),
        ActionPermission::AlwaysAsk
    );

    // Denylist union: policy + profile, deduplicated.
    let merged = merge_denylists(
        Some(vec![pred("rm .*")]),
        vec![pred("rm .*"), pred("git push.*")],
    );
    assert_eq!(merged.len(), 2);
    assert!(merged.iter().any(|item| item.matches("rm -rf /")));
    assert!(
        merged
            .iter()
            .any(|item| item.matches("git push origin main"))
    );

    // Allowlist: policy wins when provided, otherwise profile.
    assert_eq!(
        merge_allowlist(Some(vec!["policy"]), vec!["profile"]).len(),
        1
    );
    assert_eq!(
        merge_allowlist::<&str>(None, vec!["profile"]),
        vec!["profile"]
    );
}

#[test]
fn test_speedbump_write_to_pty_persists_to_active_profile() {
    App::test((), |mut app| async move {
        let PermissionsTestState {
            convo_id,
            permissions,
            terminal_view_id,
            ..
        } = initialize_permissions_test(&mut app);

        permissions.update(&mut app, |model, ctx| {
            model.set_always_allow_write_to_pty(true, terminal_view_id, ctx);
        });

        // The write went to the persisted default profile, not a session-only
        // override.
        let config = app.read(|ctx| {
            crate::settings::AISettings::as_ref(ctx)
                .execution_profiles
                .value()
                .clone()
        });
        let default = config
            .profile(&crate::ai::execution_profiles::ExecutionProfileId::default_profile())
            .unwrap();
        assert_eq!(default.write_to_pty, WriteToPtyPermission::AlwaysAllow);

        permissions.read(&app, |model, ctx| {
            let result = model.can_write_to_pty(&convo_id, Some(terminal_view_id), ctx);
            assert_eq!(result, WriteToPtyPermission::AlwaysAllow);
        });
    })
}

#[test]
fn test_deleted_active_profile_falls_back_to_default() {
    App::test((), |mut app| async move {
        let PermissionsTestState {
            convo_id,
            permissions,
            terminal_view_id,
            ..
        } = initialize_permissions_test(&mut app);

        let profiles_handle = crate::ai::execution_profiles::AIExecutionProfilesModel::handle(&app);
        let custom_id = profiles_handle
            .update(&mut app, |profiles, ctx| profiles.create_profile(ctx))
            .unwrap();
        profiles_handle.update(&mut app, |profiles, ctx| {
            profiles.set_execute_commands(&custom_id, ActionPermission::AlwaysAllow, ctx);
            assert!(profiles.set_session_profile_override(terminal_view_id, &custom_id, ctx));
        });

        // While active, the session sees the custom profile's permissions.
        permissions.read(&app, |model, ctx| {
            assert_eq!(
                model.get_execute_commands_setting(Some(terminal_view_id), ctx),
                ActionPermission::AlwaysAllow
            );
        });

        profiles_handle.update(&mut app, |profiles, ctx| {
            profiles.delete_profile(&custom_id, ctx);
        });

        permissions.read(&app, |model, ctx| {
            assert_eq!(
                model.get_execute_commands_setting(Some(terminal_view_id), ctx),
                ActionPermission::AlwaysAsk
            );
        });
    })
}

#[test]
fn test_profile_edit_is_immediate_for_using_sessions() {
    App::test((), |mut app| async move {
        let PermissionsTestState {
            convo_id,
            permissions,
            terminal_view_id,
            ..
        } = initialize_permissions_test(&mut app);

        profiles_update_set_execute(&mut app, ActionPermission::AlwaysAsk);

        permissions.read(&app, |model, ctx| {
            let result = model.can_autoexecute_command(
                &convo_id,
                "cargo build",
                EscapeChar::Backslash,
                /* is_read_only = */ false,
                /* is_risky    = */ None,
                Some(terminal_view_id),
                ctx,
            );
            assert!(!result.is_allowed());
        });

        profiles_update_set_execute(&mut app, ActionPermission::AlwaysAllow);

        permissions.read(&app, |model, ctx| {
            let result = model.can_autoexecute_command(
                &convo_id,
                "cargo build",
                EscapeChar::Backslash,
                /* is_read_only = */ false,
                /* is_risky    = */ None,
                Some(terminal_view_id),
                ctx,
            );
            assert!(result.is_allowed());
        });
    })
}

fn profiles_update_set_execute(app: &mut App, permission: ActionPermission) {
    crate::ai::execution_profiles::AIExecutionProfilesModel::handle(app).update(
        app,
        |profiles, ctx| {
            profiles.set_execute_commands(
                &crate::ai::execution_profiles::ExecutionProfileId::default_profile(),
                permission,
                ctx,
            );
        },
    );
}
