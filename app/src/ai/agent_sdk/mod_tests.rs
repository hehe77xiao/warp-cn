use warp_cli::agent::{
    Harness, HarnessTransport, RepositoryForge, RepositoryHeadRef, RepositoryPreparationOverride,
};

use super::{CommandAuthentication, command_authentication};
use crate::ai::agent_sdk::driver::AgentDriverOptions;
use crate::ai::agent_sdk::driver::environment::WorkspaceConfiguration;
use crate::ai::agent_types::{CodeForge, SourceRepo};

#[test]
fn driver_validation_uses_live_repository_membership() {
    let source_repos = vec![
        SourceRepo::new(
            CodeForge::GitHub,
            "warpdotdev".to_string(),
            "warp".to_string(),
        ),
        SourceRepo::new(
            CodeForge::GitHub,
            "warpdotdev".to_string(),
            "added-after-dispatch".to_string(),
        ),
    ];
    let repository_preparation_overrides = vec![RepositoryPreparationOverride {
        code_forge: RepositoryForge::GitHub,
        repo_owner: "WarpDotDev".to_string(),
        repo_name: "Warp".to_string(),
        head: RepositoryHeadRef::CommitSha("0123456789abcdef0123456789abcdef01234567".to_string()),
        clone_from: Some(warp_cli::agent::RepositoryIdentity {
            code_forge: RepositoryForge::GitHub,
            repo_owner: "warpdotdev".to_string(),
            repo_name: "warp-for-benchmarks".to_string(),
        }),
        preserve_origin: true,
    }];

    let workspace = WorkspaceConfiguration::from_legacy(
        Vec::new(),
        source_repos,
        repository_preparation_overrides,
        false,
    )
    .unwrap();

    assert_eq!(
        workspace.source_repos,
        vec![
            SourceRepo::new(
                CodeForge::GitHub,
                "warpdotdev".to_string(),
                "warp".to_string(),
            ),
            SourceRepo::new(
                CodeForge::GitHub,
                "warpdotdev".to_string(),
                "added-after-dispatch".to_string(),
            ),
        ]
    );
}

pub(crate) fn agent_driver_options() -> AgentDriverOptions {
    AgentDriverOptions {
        working_dir: std::env::current_dir().unwrap(),
        task_id: None,
        use_factory_repositories: false,
        experimental: None,
        parent_run_id: None,
        idle_on_complete: None,
        idle_on_fail: None,
        resume: None,
        workspace: WorkspaceConfiguration::default(),
        computer_use_config: None,
        selected_harness: Harness::Oz,
        harness_transport: HarnessTransport::Pty,
        third_party_harness_model_config: None,
        skip_initial_turn: false,
        strict_mcp_startup: false,
        mcp_startup_timeout: None,
    }
}

#[test]
fn pending_api_key_is_selected_for_command_authentication() {
    assert_eq!(
        command_authentication(Some("api-key".to_owned())),
        Some(CommandAuthentication::PendingApiKey("api-key".to_owned()))
    );
}

#[test]
fn no_pending_api_key_has_no_authentication_source() {
    assert_eq!(command_authentication(None), None);
}
