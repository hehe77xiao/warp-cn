//! Agent SDK entry points for invoking Agent-related functionality from the app.
//! For now this provides a simple runner that echoes the received command.

use std::fmt::Write;
use std::path::Path;

use anyhow::Context;
pub use driver::AgentDriver;
use driver::AgentDriverError;
pub(crate) use driver::harness::{task_env_vars, validate_cli_installed};
use telemetry::CliTelemetryEvent;
use tracing::Instrument as _;
use warp_cli::agent::{
    AgentCommand, AgentProfileCommand, Harness, OutputFormat, Prompt, RunAgentArgs,
};
use warp_cli::mcp::MCPCommand;
use warp_cli::model::ModelCommand;
use warp_cli::{CliCommand, GlobalOptions};
use warp_core::features::FeatureFlag;
use warp_errors::report_error;
#[cfg(not(target_family = "wasm"))]
use warp_logging::log_file_path;
use warp_server_client::iap::{IapManager, IapManagerEvent};
use warpui::platform::TerminationMode;
use warpui::{AppContext, ModelSpawner, SingletonEntity};

use crate::ai::agent_sdk::driver::harness::{HarnessKind, harness_kind};
use crate::ai::agent_sdk::driver::{AgentDriverOptions, AgentRunPrompt, Task};
use crate::ai::agent_sdk::mcp_config::build_mcp_servers_from_specs;
use crate::ai::agent_sdk::setup_observability::{
    OzRunTimelineEvent, SetupClientEventReporter, SetupStep,
};
use crate::ai::ambient_agents::AmbientAgentTaskId;
use crate::ai::ambient_agents::task::HarnessConfig;
use crate::ai::llms::LLMId;
use crate::ai::skills::{
    ResolveSkillError, ResolvedSkill, clone_repo_for_skill, resolve_skill_spec,
};
use crate::auth::AuthStateProvider;
use crate::auth::auth_manager::{AuthManager, AuthManagerEvent};
use crate::send_telemetry_sync_from_app_ctx;
use crate::server::server_api::ServerApiProvider;
use crate::server::server_api::ai::AgentConfigSnapshot;

mod agent_config;
mod common;
mod config_file;
pub(crate) mod driver;
#[cfg(not(target_family = "wasm"))]
#[cfg(not(target_family = "wasm"))]
mod mcp;
mod mcp_config;
mod model;
pub mod output;
pub(crate) mod retry;
pub(crate) mod setup_observability;
mod telemetry;
mod text_layout;

pub(crate) fn run_environment_checkout(
    args: &warp_cli::environment_checkout::EnvironmentCheckoutArgs,
) -> anyhow::Result<()> {
    #[cfg(feature = "local_fs")]
    {
        driver::environment_checkout::run(args)
    }
    #[cfg(not(feature = "local_fs"))]
    {
        let _ = args;
        Err(anyhow::anyhow!(
            "environment checkout requires filesystem support"
        ))
    }
}

/// Run a Warp CLI command.
#[tracing::instrument(name = "agent_sdk::run", skip_all, err, fields(tags.cloud_agent = true))]
pub fn run(
    ctx: &mut AppContext,
    command: CliCommand,
    global_options: GlobalOptions,
) -> anyhow::Result<()> {
    let event = command_to_telemetry_event(&command);
    send_telemetry_sync_from_app_ctx!(event, ctx);

    launch_command(ctx, command, global_options)
}

/// Dispatch a CLI command to its handler.
fn dispatch_command(
    ctx: &mut AppContext,
    command: CliCommand,
    global_options: GlobalOptions,
) -> anyhow::Result<()> {
    match command {
        CliCommand::Agent(agent_cmd) => run_agent(ctx, global_options, agent_cmd),
        CliCommand::EnvironmentCheckout(args) => run_environment_checkout(&args),
        CliCommand::MCP(mcp_cmd) => mcp::run(ctx, global_options, mcp_cmd),
        CliCommand::Model(model_cmd) => model::run(ctx, global_options, model_cmd),
    }
}

fn format_skill_resolution_error(err: ResolveSkillError) -> String {
    match err {
        ResolveSkillError::NotFound { skill } => {
            format!("Skill '{skill}' not found")
        }
        ResolveSkillError::RepoNotFound { repo } => {
            format!("Repository '{repo}' not found")
        }
        ResolveSkillError::Ambiguous { skill, candidates } => {
            let mut msg = format!(
                "Skill '{skill}' is ambiguous; specify as repo:skill_name\n\nCandidates:\n"
            );
            for path in candidates {
                msg.push_str(&format!("- {}\n", path.display()));
            }
            msg
        }
        ResolveSkillError::OrgMismatch {
            repo,
            expected,
            found,
        } => {
            format!("Repository '{repo}' found but belongs to org '{found}', expected '{expected}'")
        }
        ResolveSkillError::ParseFailed { path, message } => {
            format!("Failed to parse skill file {}: {message}", path.display())
        }
        ResolveSkillError::CloneFailed { org, repo, message } => {
            format!("Failed to clone repository '{org}/{repo}': {message}")
        }
    }
}

/// Run the agent with the provided command.
fn run_agent(
    ctx: &mut AppContext,
    global_options: GlobalOptions,
    command: AgentCommand,
) -> anyhow::Result<()> {
    match command {
        AgentCommand::Run(args) => {
            if args.task_id.is_some() || args.conversation.is_some() {
                return Err(anyhow::anyhow!(
                    "cloud agent task and conversation arguments are unavailable in this build"
                ));
            }
            if args.skill.is_some() && !FeatureFlag::OzPlatformSkills.is_enabled() {
                return Err(anyhow::anyhow!("unexpected argument '--skill' found"));
            }
            if args.harness != Harness::Oz && !FeatureFlag::AgentHarness.is_enabled() {
                return Err(anyhow::anyhow!("unexpected argument '--harness' found"));
            }
            if args.harness == Harness::OpenCode {
                return Err(anyhow::anyhow!(
                    "The opencode harness is only supported for local child agent launches."
                ));
            }
            if args.harness_transport.is_some() && !FeatureFlag::AcpHarness.is_enabled() {
                return Err(anyhow::anyhow!(
                    "unexpected argument '--harness-transport' found"
                ));
            }

            // Start the agent driver runner, which will handle the rest of the setup steps
            // (managing both sync and async steps) as well as triggering the driver.
            let runner = ctx.add_singleton_model(|_| AgentDriverRunner);
            runner.update(ctx, move |_, ctx| {
                let spawner = ctx.spawner();
                ctx.spawn(
                    AgentDriverRunner::setup_and_run_driver(
                        spawner,
                        args,
                        global_options.output_format,
                    ),
                    |_, result, _ctx| {
                        if let Err(e) = result {
                            report_fatal_error(e.into(), _ctx);
                        }
                    },
                );
            });

            Ok(())
        }
        AgentCommand::Profile(AgentProfileCommand::List) => {
            list_execution_profiles(ctx, global_options.output_format)
        }
        AgentCommand::Skills(_) => agent_config::list_skills(),
    }
}

/// Print the local execution-profile collection: ID, name, default marker.
fn list_execution_profiles(
    ctx: &mut AppContext,
    output_format: OutputFormat,
) -> anyhow::Result<()> {
    use comfy_table::Cell;
    use serde::Serialize;
    use warp_core::settings::Setting as _;

    use crate::ai::agent_sdk::output::{self, TableFormat};
    use crate::settings::AISettings;

    #[derive(Serialize)]
    struct ProfileListItem {
        id: String,
        name: String,
        is_default: bool,
    }

    impl TableFormat for ProfileListItem {
        fn header() -> Vec<Cell> {
            vec![
                Cell::new("PROFILE ID"),
                Cell::new("NAME"),
                Cell::new("DEFAULT"),
            ]
        }

        fn row(&self) -> Vec<Cell> {
            vec![
                Cell::new(&self.id),
                Cell::new(&self.name),
                Cell::new(if self.is_default { "yes" } else { "no" }),
            ]
        }
    }

    let config = AISettings::as_ref(ctx).execution_profiles.value().clone();
    let items = config
        .profiles()
        .map(|(id, profile)| ProfileListItem {
            id: id.to_string(),
            name: profile.name.clone(),
            is_default: id.is_default(),
        })
        .collect::<Vec<_>>();
    output::print_list(items, output_format);
    ctx.terminate_app(TerminationMode::ForceTerminate, None);
    Ok(())
}

/// Resolve `--profile` against the local collection. Unknown IDs fail
/// explicitly instead of silently falling back to `default`.
fn resolve_cli_profile(
    profile: Option<&str>,
    ctx: &AppContext,
) -> anyhow::Result<Option<crate::ai::execution_profiles::ExecutionProfileId>> {
    use warp_core::settings::Setting as _;

    use crate::settings::AISettings;

    let Some(profile) = profile else {
        return Ok(None);
    };
    let id = crate::ai::execution_profiles::ExecutionProfileId::parse(profile)
        .ok_or_else(|| anyhow::anyhow!("unknown execution profile '{profile}'"))?;
    let config = AISettings::as_ref(ctx).execution_profiles.value();
    if config.profile(&id).is_none() {
        return Err(anyhow::anyhow!("unknown execution profile '{profile}'"));
    }
    Ok(Some(id))
}

/// Build the merged agent configuration from all sources and the Task for the driver.
/// Merge precedence: file < CLI < skill
fn build_merged_config_and_task(
    args: &RunAgentArgs,
    resolved_skill: &Option<ResolvedSkill>,
    prompt: &Option<Prompt>,
    ctx: &mut AppContext,
) -> anyhow::Result<(AgentConfigSnapshot, Task)> {
    // Server-side prompt resolution (task_id is set): the task config already lives on the
    // server and individual CLI flags (--model, --mcp, etc.) are the only local overrides.
    // No config file is involved — the worker never passes --file alongside --task-id.
    if args.task_id.is_some() {
        return build_server_side_task(args, resolved_skill, ctx);
    }

    let loaded_file = match args.config_file.file.as_deref() {
        Some(path) => Some(config_file::load_config_file(path)?),
        None => None,
    };

    let cli_mcp_servers = build_mcp_servers_from_specs(&args.all_mcp_specs())?;

    // `--profile` must resolve against the local collection; unknown IDs fail
    // explicitly instead of silently falling back to `default`.
    let resolved_profile = resolve_cli_profile(args.profile.as_deref(), ctx)?;
    let profile_base_model = resolved_profile.as_ref().and_then(|id| {
        crate::settings::AISettings::as_ref(ctx)
            .execution_profiles
            .profile(id)
            .and_then(|profile| profile.base_model.clone())
    });

    // Merge precedence: file < CLI < skill
    let file_merged = config_file::merge_with_precedence(loaded_file.as_ref(), Default::default());

    // Runner support is gated. The `run` command has no `--runner` flag, but a
    // config file can still set `runner_id`, so reject it when the flag is off.
    if file_merged.runner_id.is_some() && !FeatureFlag::CloudRunners.is_enabled() {
        return Err(anyhow::anyhow!(
            "`runner_id` is set in the config file but runner support is not enabled"
        ));
    }

    // Skill provides base_prompt and optionally name
    let (skill_name, runtime_base_prompt) = match resolved_skill {
        Some(skill) => (Some(skill.name.clone()), Some(skill.instructions.clone())),
        None => (None, None),
    };

    // When a non-Oz harness is active, --model targets the harness rather than the Oz model.
    let harness_model_id = if args.harness != Harness::Oz {
        args.model.model.clone()
    } else {
        None
    };
    let harness_override = (args.harness != Harness::Oz).then_some(HarnessConfig {
        harness_type: args.harness,
        model_id: harness_model_id,
        reasoning_level: None,
    });

    let oz_model = if args.harness == Harness::Oz {
        args.model
            .model
            .clone()
            .or(file_merged.model_id)
            .or(profile_base_model.map(|id| id.to_string()))
    } else {
        None
    };

    let mut merged_config = AgentConfigSnapshot {
        experimental: None,
        // CLI name > skill name > file name
        name: args.name.clone().or(skill_name).or(file_merged.name),
        environment_id: args.environment.clone().or(file_merged.environment_id),
        runner_id: file_merged.runner_id,
        model_id: oz_model,
        // Skill base_prompt takes precedence over file base_prompt
        base_prompt: runtime_base_prompt.clone().or(file_merged.base_prompt),
        mcp_servers: config_file::merge_mcp_servers(file_merged.mcp_servers, cli_mcp_servers),
        profile_id: resolved_profile.as_ref().map(|id| id.to_string()),
        worker_host: file_merged.worker_host,
        skill_spec: file_merged.skill_spec,
        computer_use_enabled: args
            .computer_use
            .computer_use_override()
            .or(file_merged.computer_use_enabled),
        harness: harness_override,
        harness_auth_secrets: None,
        additional_source_repos: None,
    };

    let runtime_mcp_specs = match merged_config.mcp_servers.as_ref() {
        Some(mcp_servers) => config_file::mcp_specs_from_mcp_servers(mcp_servers)?,
        None => Vec::new(),
    };

    let model_override: Option<LLMId> = merged_config
        .model_id
        .as_deref()
        .filter(|_| args.harness == Harness::Oz)
        .map(|model_id| common::validate_agent_mode_base_model_id(model_id, ctx))
        .transpose()?;

    // Keep the task config snapshot aligned with the effective model selection.
    merged_config.model_id = model_override.clone().map(|id| id.to_string());

    // Combine base_prompt with user prompt locally.
    let local_prompt = match (merged_config.base_prompt.as_deref(), prompt) {
        (Some(base_prompt), Some(Prompt::PlainText(user_prompt))) => {
            Prompt::PlainText(format!("{base_prompt}\n\n{user_prompt}"))
        }
        (Some(base_prompt), None) => {
            // Skill-only invocation: use skill instructions as the prompt
            Prompt::PlainText(base_prompt.to_string())
        }
        (_, Some(p)) => p.clone(),
        (None, None) => {
            return Err(anyhow::anyhow!(AgentDriverError::InvalidRuntimeState));
        }
    };

    let task = Task {
        prompt: AgentRunPrompt::Local(resolve_prompt(&local_prompt, ctx)?),
        model: model_override,
        profile: resolved_profile.as_ref().map(|id| id.to_string()),
        mcp_specs: runtime_mcp_specs,
        harness: harness_kind(args.harness, args.harness_transport.unwrap_or_default())?,
    };

    Ok((merged_config, task))
}

/// Build the task for server-side prompt resolution (task_id is set).
/// Only CLI args contribute — no config file merge needed.
fn build_server_side_task(
    args: &RunAgentArgs,
    resolved_skill: &Option<ResolvedSkill>,
    ctx: &mut AppContext,
) -> anyhow::Result<(AgentConfigSnapshot, Task)> {
    let cli_mcp_servers = build_mcp_servers_from_specs(&args.all_mcp_specs())?;

    let runtime_mcp_specs = match cli_mcp_servers.as_ref() {
        Some(mcp_servers) => config_file::mcp_specs_from_mcp_servers(mcp_servers)?,
        None => Vec::new(),
    };

    let harness_model_id = if args.harness != Harness::Oz {
        args.model.model.clone()
    } else {
        None
    };
    let model_override: Option<LLMId> = if args.harness == Harness::Oz {
        args.model
            .model
            .as_deref()
            .map(|model_id| common::validate_agent_mode_base_model_id(model_id, ctx))
            .transpose()?
    } else {
        None
    };

    let harness_override = (args.harness != Harness::Oz).then_some(HarnessConfig {
        harness_type: args.harness,
        model_id: harness_model_id,
        reasoning_level: None,
    });

    let skill_name = resolved_skill.as_ref().map(|s| s.name.clone());
    let resolved_profile = resolve_cli_profile(args.profile.as_deref(), ctx)?;
    let profile_base_model = resolved_profile.as_ref().and_then(|id| {
        crate::settings::AISettings::as_ref(ctx)
            .execution_profiles
            .profile(id)
            .and_then(|profile| profile.base_model.clone())
    });
    let effective_model = model_override.clone().or(profile_base_model.clone());
    let model_id_string = effective_model.as_ref().map(|id| id.to_string());
    let profile = resolved_profile.as_ref().map(|id| id.to_string());
    let environment = args.environment.clone();

    let config = AgentConfigSnapshot {
        experimental: None,
        name: args.name.clone().or(skill_name),
        environment_id: environment.clone(),
        runner_id: None,
        model_id: model_id_string,
        base_prompt: None,
        mcp_servers: cli_mcp_servers,
        profile_id: profile.clone(),
        worker_host: None,
        skill_spec: None,
        computer_use_enabled: args.computer_use.computer_use_override(),
        harness: harness_override,
        harness_auth_secrets: None,
        additional_source_repos: None,
    };

    let skill = resolved_skill.as_ref().map(|s| s.parsed_skill.clone());

    let task = Task {
        prompt: AgentRunPrompt::ServerSide {
            skill,
            attachments_dir: None,
        },
        model: effective_model,
        profile,
        mcp_specs: runtime_mcp_specs,
        harness: harness_kind(args.harness, args.harness_transport.unwrap_or_default())?,
    };

    Ok((config, task))
}

/// Resolve a `Prompt` to a plain string.
fn resolve_prompt(prompt: &Prompt, _ctx: &AppContext) -> Result<String, AgentDriverError> {
    match prompt {
        Prompt::PlainText(prompt_str) => Ok(prompt_str.to_string()),
        Prompt::SavedPrompt(workflow_id) => {
            Err(AgentDriverError::AIWorkflowNotFound(workflow_id.to_owned()))
        }
    }
}

/// Singleton model that provides a ModelContext for spawning async operations
/// when starting the agent driver.
struct AgentDriverRunner;
impl warpui::Entity for AgentDriverRunner {
    type Event = ();
}

impl warpui::SingletonEntity for AgentDriverRunner {}

impl AgentDriverRunner {
    #[tracing::instrument(skip_all, err, fields(
        tags.cloud_agent = true,
        args.sandboxed = args.sandboxed,
        args.computer_use = args.computer_use.computer_use,
        args.no_computer_use = args.computer_use.no_computer_use
    ))]
    async fn setup_and_run_driver(
        foreground: ModelSpawner<Self>,
        args: RunAgentArgs,
        output_format: OutputFormat,
    ) -> Result<(), AgentDriverError> {
        let result: Result<(), AgentDriverError> = async {
            Self::set_ambient_agent_task_id(&foreground, None).await?;
            let setup_events = foreground
                .spawn(|_, ctx| SetupClientEventReporter::new(ctx.background_executor()))
                .await?;
            setup_events
                .post_timeline_event(OzRunTimelineEvent::WorkerContainerReady)
                .await;

            let (mut driver_options, task) = Self::build_driver_options_and_task(
                &foreground,
                args,
                &setup_events,
            )
            .await?;

            match &task.harness {
                HarnessKind::Unsupported(harness) => {
                    return Err(AgentDriverError::HarnessSetupFailed {
                        harness: harness.to_string(),
                        reason: format!(
                            "The {harness} harness is only supported for local child agent launches."
                        ),
                    });
                }
                HarnessKind::Oz | HarnessKind::ThirdParty(_) => {}
            }

            if let HarnessKind::ThirdParty(harness) = &task.harness {
                harness.validate()?;
            }

            if let Some(task_id) = driver_options.task_id {
                driver::write_run_started(&task_id.to_string(), output_format);
            }

            foreground
                .spawn(move |_, ctx| {
                    Self::create_and_run_driver(
                        ctx,
                        driver_options,
                        output_format,
                        task,
                    );
                })
                .await?;

            Ok(())
        }
        .await;

        if let Err(err) = &result {
            report_error!(err);
        }
        result
    }

    async fn set_ambient_agent_task_id(
        foreground: &ModelSpawner<Self>,
        task_id: Option<AmbientAgentTaskId>,
    ) -> Result<(), AgentDriverError> {
        #[cfg(feature = "crash_reporting")]
        if let Some(task_id) = task_id {
            crate::crash_reporting::set_task_id_tag(&task_id.to_string());
        }
        foreground
            .spawn(move |_, ctx| {
                ServerApiProvider::handle(ctx)
                    .as_ref(ctx)
                    .get()
                    .set_ambient_agent_task_id(task_id);
            })
            .await?;
        Ok(())
    }

    /// Resolve the skill spec from args, if one was provided.
    ///
    /// In sandboxed mode with a fully-qualified spec (org + repo), the repo is
    /// cloned first since it may not exist locally. Otherwise we resolve directly
    /// against the local filesystem.
    async fn resolve_skill(
        foreground: &ModelSpawner<Self>,
        args: &RunAgentArgs,
        working_dir: &Path,
        setup_events: &SetupClientEventReporter,
    ) -> Result<Option<ResolvedSkill>, AgentDriverError> {
        if !FeatureFlag::OzPlatformSkills.is_enabled() {
            return Ok(None);
        }
        let Some(skill_spec) = args.skill.clone() else {
            return Ok(None);
        };

        // In sandboxed mode with a fully-qualified spec, clone the repo first.
        let needs_clone = args.sandboxed && skill_spec.org.is_some() && skill_spec.repo.is_some();
        if needs_clone {
            let org = skill_spec.org.as_ref().expect("org checked above");
            let repo_name = skill_spec.repo.as_ref().expect("repo checked above");
            log::info!("Cloning {org}/{repo_name} for skill resolution in sandboxed mode");
            setup_events
                .record_result(SetupStep::SkillRepoClone, async {
                    clone_repo_for_skill(org, repo_name, working_dir)
                        .await
                        .map_err(|err| {
                            AgentDriverError::SkillResolutionFailed(format_skill_resolution_error(
                                err,
                            ))
                        })
                })
                .await?;
        }

        let working_dir_buf = working_dir.to_path_buf();
        let skill = foreground
            .spawn(move |_, ctx| resolve_skill_spec(&skill_spec, &working_dir_buf, ctx))
            .await?
            .map_err(|err| {
                AgentDriverError::SkillResolutionFailed(format_skill_resolution_error(err))
            })?;
        log::debug!(
            "Resolved skill '{}' from {}",
            skill.name,
            skill.skill_path.display()
        );
        Ok(Some(skill))
    }

    /// Builds the AgentDriverOptions and Task for a local agent run.
    async fn build_driver_options_and_task(
        foreground: &ModelSpawner<Self>,
        args: RunAgentArgs,
        setup_events: &SetupClientEventReporter,
    ) -> Result<(AgentDriverOptions, Task), AgentDriverError> {
        // Get the working directory
        let working_dir = match args.cwd.as_ref() {
            Some(dir) => dunce::canonicalize(dir)
                .with_context(|| format!("Unable to resolve {}", dir.display())),
            None => std::env::current_dir().context("Unable to determine working directory"),
        }
        .map_err(AgentDriverError::ConfigBuildFailed)?;

        // Resolve the skill, if we have one
        let resolved_skill =
            Self::resolve_skill(foreground, &args, &working_dir, setup_events).await?;

        let prompt = args.prompt_arg.to_prompt();

        // Build the AgentConfigSnapshot, Task, and AgentDriverOptions
        let (
            _,
            task,
            mut driver_options,
            repository_preparation_overrides,
            remove_repository_origins,
        ) = foreground
            .spawn(move |_, ctx| -> anyhow::Result<_> {
                let (merged_config, task) =
                    build_merged_config_and_task(&args, &resolved_skill, &prompt, ctx)?;

                let third_party_harness_model_config = merged_config
                    .harness
                    .as_ref()
                    .and_then(|h| h.model_config());
                let driver_options = driver::AgentDriverOptions {
                    working_dir: working_dir.clone(),
                    task_id: None,
                    use_factory_repositories: false,
                    experimental: None,
                    parent_run_id: None,
                    idle_on_complete: args.idle_on_complete.map(|d| d.into()),
                    idle_on_fail: args.effective_idle_on_fail().map(|d| d.into()),
                    resume: None,
                    workspace: driver::environment::WorkspaceConfiguration::default(),
                    computer_use_config: None,
                    selected_harness: args.harness,
                    harness_transport: args.harness_transport.unwrap_or_default(),
                    third_party_harness_model_config,
                    skip_initial_turn: args.skip_initial_turn,
                    strict_mcp_startup: args.strict_mcp_startup,
                    mcp_startup_timeout: args.mcp_startup_timeout.map(|duration| duration.into()),
                };

                Ok((
                    merged_config,
                    task,
                    driver_options,
                    args.repository_preparation_overrides,
                    args.remove_repository_origins,
                ))
            })
            .await?
            .map_err(AgentDriverError::ConfigBuildFailed)?;

        driver_options.workspace = driver::environment::WorkspaceConfiguration::from_legacy(
            Vec::new(),
            Vec::new(),
            repository_preparation_overrides,
            remove_repository_origins,
        )?;

        Ok((driver_options, task))
    }

    /// Create the AgentDriver and start running the task.
    #[tracing::instrument(skip_all, fields(tags.cloud_agent = true))]
    fn create_and_run_driver(
        ctx: &mut AppContext,
        driver_options: driver::AgentDriverOptions,
        output_format: OutputFormat,
        task: driver::Task,
    ) {
        // Initializing the driver will fail if not logged in. Since we check that above, panic here - it's difficult to
        // fallibly instantiate a UI framework model.
        let driver = ctx.add_singleton_model(|ctx| {
            AgentDriver::new(driver_options, ctx).expect("Could not initialize driver")
        });

        driver.update(ctx, |driver, ctx| {
            driver.set_output_format(output_format);
            let span =
                tracing::info_span!("AgentDriver::run", tags.cloud_agent = true, ?task.model, ?task.harness);
            let agent_future = span
                .in_scope(|| driver.run(task, ctx))
                .instrument(span);

            ctx.spawn(agent_future, |_, result, ctx| match result {
                Ok(()) => {
                    ctx.terminate_app(TerminationMode::ForceTerminate, None);
                }
                Err(err) => {
                    report_fatal_error(err.into(), ctx);
                }
            });
        });
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
enum CommandAuthentication {
    PendingApiKey(String),
}

fn command_authentication(pending_api_key: Option<String>) -> Option<CommandAuthentication> {
    pending_api_key.map(CommandAuthentication::PendingApiKey)
}

/// Returns `true` if the given CLI command requires authentication.
fn command_requires_auth(command: &CliCommand) -> bool {
    match command {
        CliCommand::Agent(agent_cmd) => match agent_cmd {
            AgentCommand::Run { .. } => true,
            AgentCommand::Profile(sub) => match sub {
                AgentProfileCommand::List => true,
            },
            AgentCommand::Skills(_) => true,
        },
        CliCommand::MCP(mcp_cmd) => match mcp_cmd {
            MCPCommand::List => true,
        },
        CliCommand::Model(model_cmd) => match model_cmd {
            ModelCommand::List(_) => true,
        },
        CliCommand::EnvironmentCheckout(_) => false,
    }
}

/// Launch a CLI command, checking authentication first if needed.
///
/// If auth is not required, dispatches the command immediately.
/// If auth is required, validates an explicit API key or refreshes persisted
/// credentials before launching the command.
fn launch_command(
    ctx: &mut AppContext,
    command: CliCommand,
    global_options: GlobalOptions,
) -> anyhow::Result<()> {
    let parent_span = tracing::Span::current();
    let requires_auth = command_requires_auth(&command);

    if !requires_auth {
        return dispatch_command(ctx, command, global_options);
    }

    let cli_name = warp_cli::binary_name().unwrap_or_else(|| "warp".to_string());

    let auth_state = AuthStateProvider::handle(ctx).as_ref(ctx).get();
    let Some(authentication) = command_authentication(global_options.api_key.clone()) else {
        if auth_state.is_logged_in() {
            return dispatch_command(ctx, command, global_options);
        }
        return Err(anyhow::anyhow!(
            "You are not logged in - please log in with `{cli_name} login` to continue."
        ));
    };

    // On staging the warp-server is fronted by IAP, so establish an IAP token
    // before *any* warp-server request.
    let iap = IapManager::handle(ctx);
    if !iap.as_ref(ctx).is_enabled() || iap.as_ref(ctx).has_valid_token() {
        authenticate_and_dispatch(ctx, command, global_options, authentication, parent_span);
        return Ok(());
    }

    let mut handled = false;
    let parent_span_for_iap = parent_span.clone();
    ctx.subscribe_to_model(&iap, move |_, event, ctx| {
        let _guard = parent_span_for_iap.enter();
        if handled {
            return;
        }
        match event {
            IapManagerEvent::StateChanged
                if IapManager::handle(ctx).as_ref(ctx).has_valid_token() =>
            {
                handled = true;
                authenticate_and_dispatch(
                    ctx,
                    command.clone(),
                    global_options.clone(),
                    authentication.clone(),
                    parent_span.clone(),
                );
            }
            IapManagerEvent::AccessUnavailable => {
                handled = true;
                report_fatal_error(
                    anyhow::anyhow!("Timed out establishing IAP access to warp-server."),
                    ctx,
                );
            }
            _ => {}
        }
    });

    iap.update(ctx, |manager, ctx| manager.ensure_access(ctx));

    Ok(())
}

/// Subscribes to auth events, authenticates, and dispatches the command once
/// auth completes. Assumes IAP access (if applicable) is already established.
fn authenticate_and_dispatch(
    ctx: &mut AppContext,
    command: CliCommand,
    global_options: GlobalOptions,
    authentication: CommandAuthentication,
    parent_span: tracing::Span,
) {
    let _cli_name = warp_cli::binary_name().unwrap_or_else(|| "warp".to_string());

    // Subscribe to auth events and wait for validation before running the command.
    let mut dispatched = false;
    ctx.subscribe_to_model(&AuthManager::handle(ctx), move |_, event, ctx| {
        let _guard = parent_span.enter();
        if dispatched {
            return;
        }
        match event {
            AuthManagerEvent::AuthComplete => {
                dispatched = true;
                if let Err(err) = dispatch_command(ctx, command.clone(), global_options.clone()) {
                    report_fatal_error(err, ctx);
                }
            }
            AuthManagerEvent::AuthFailed(err) => {
                dispatched = true;
                report_fatal_error(anyhow::anyhow!("Authentication failed: {err:#}"), ctx);
            }
        }
    });

    // Trigger authentication - the subscription above will handle the result.
    AuthManager::handle(ctx).update(ctx, |auth_manager, ctx| match authentication {
        CommandAuthentication::PendingApiKey(api_key) => {
            auth_manager.authenticate_api_key(api_key, ctx);
        }
    });
}

/// Report a fatal error and terminate the app.
fn report_fatal_error(err: anyhow::Error, ctx: &mut AppContext) {
    let mut message = err.to_string();
    for cause in err.chain().skip(1) {
        let _ = write!(&mut message, "\n=> {cause}");
    }

    tracing::event!(tracing::Level::ERROR, tags.cloud_agent = true, message);

    #[cfg(not(target_family = "wasm"))]
    {
        if let Ok(path) = log_file_path() {
            let _ = write!(
                message,
                "\n\nFor more information, check Warp logs at {}",
                path.display()
            );
        }
    }

    let error = anyhow::anyhow!(message);
    ctx.terminate_app(TerminationMode::ForceTerminate, Some(Err(error)));
}

/// Map each CLI command into a telemetry event to emit when it's executed.
fn command_to_telemetry_event(command: &CliCommand) -> CliTelemetryEvent {
    match command {
        CliCommand::Agent(AgentCommand::Run(args)) => CliTelemetryEvent::AgentRun {
            gui: args.gui,
            requested_mcp_servers: args.mcp_specs.len() + args.mcp_servers.len(),
            has_environment: args.environment.is_some(),
            task_id: args.task_id.clone(),
            harness: args.harness.to_string(),
        },
        CliCommand::Agent(AgentCommand::Profile(sub)) => match sub {
            AgentProfileCommand::List => CliTelemetryEvent::AgentProfileList,
        },
        CliCommand::Agent(AgentCommand::Skills(_)) => CliTelemetryEvent::AgentSkills,
        CliCommand::MCP(MCPCommand::List) => CliTelemetryEvent::MCPList,
        CliCommand::EnvironmentCheckout(_) => CliTelemetryEvent::EnvironmentCheckout,
        CliCommand::Model(ModelCommand::List(_)) => CliTelemetryEvent::ModelList,
    }
}

#[cfg(test)]
#[path = "mod_tests.rs"]
mod tests;
