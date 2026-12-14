//! Agent runtime configuration types (warp-cn: extracted from the removed cloud
//! object models; these are plain data types shared by local and agent runs).

use std::fmt;

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use url::Url;
use warp_cli::agent::Harness;

/// Source-control provider hosting an environment's repositories.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub enum CodeForge {
    #[default]
    #[serde(rename = "GITHUB")]
    GitHub,
    #[serde(rename = "GITLAB")]
    GitLab,
    /// Azure DevOps (Azure Repos). `owner` carries the
    /// `organization/project` pair, mirroring GitLab's nested namespaces.
    #[serde(rename = "AZURE_DEVOPS")]
    AzureDevOps,
    /// Explicit "no code forge" container value: a repo-less environment
    /// that clones nothing and relies entirely on `setup_commands`.
    #[serde(rename = "NONE")]
    None,
    // Catches a forge value this client build doesn't recognize yet (e.g. the
    // server adds one before this client updates), so the rest of the
    // environment still deserializes instead of the whole object failing.
    #[serde(other)]
    Unknown,
}

impl CodeForge {
    /// The clonable host for this forge, empty for `None`/`Unknown` since
    /// neither identifies one; callers must not fall back to `github.com`
    /// for either, which would authenticate against the wrong host.
    pub const fn host(self) -> &'static str {
        match self {
            CodeForge::GitHub => "github.com",
            CodeForge::GitLab => "gitlab.com",
            CodeForge::AzureDevOps => "dev.azure.com",
            CodeForge::None | CodeForge::Unknown => "",
        }
    }
}

impl fmt::Display for CodeForge {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CodeForge::GitHub => write!(f, "GitHub"),
            CodeForge::GitLab => write!(f, "GitLab"),
            CodeForge::AzureDevOps => write!(f, "Azure DevOps"),
            CodeForge::None => write!(f, "None"),
            CodeForge::Unknown => write!(f, "Unknown"),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct GithubRepo {
    /// Repository owner (e.g. "warpdotdev")
    pub owner: String,
    /// Repository name (e.g. "warp-internal")
    pub repo: String,
}

impl GithubRepo {
    pub fn new(owner: String, repo: String) -> Self {
        Self { owner, repo }
    }
}

impl fmt::Display for GithubRepo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.owner, self.repo)
    }
}

/// Identifies a repository and the source-control provider that hosts it.
///
/// For GitLab, `owner` contains the full, potentially nested namespace.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct SourceRepo {
    /// The repository's explicit source-control provider.
    ///
    /// When absent, a single-forge environment fills this from the container
    /// primary. A mixed environment leaves it unset so clone fails closed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code_forge: Option<CodeForge>,
    pub owner: String,
    pub repo: String,
    /// Ref to check out after cloning this repository (commit SHA, branch, or
    /// tag). Absent leaves the clone on the default branch. Benchmark trials
    /// use it to start from a pinned base commit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checkout_ref: Option<String>,
}

impl SourceRepo {
    pub fn new(code_forge: CodeForge, owner: String, repo: String) -> Self {
        Self {
            code_forge: Some(code_forge),
            owner,
            repo,
            checkout_ref: None,
        }
    }
    pub fn with_default_code_forge(&self, code_forge: CodeForge) -> Self {
        Self {
            code_forge: Some(self.code_forge.unwrap_or(code_forge)),
            owner: self.owner.clone(),
            repo: self.repo.clone(),
            checkout_ref: self.checkout_ref.clone(),
        }
    }
    /// Returns a copy of this repository pinned to `checkout_ref`.
    pub fn with_checkout_ref(mut self, checkout_ref: Option<String>) -> Self {
        self.checkout_ref = checkout_ref;
        self
    }

    pub fn https_clone_url(&self) -> String {
        // Azure Repos clone URLs carry a `_git` segment between the
        // organization/project pair and the repository, and no `.git` suffix:
        // https://dev.azure.com/{organization}/{project}/_git/{repository}.
        if self.code_forge == Some(CodeForge::AzureDevOps) {
            let mut clone_url =
                Url::parse("https://dev.azure.com").expect("valid Azure DevOps URL");
            {
                let mut path_segments = clone_url
                    .path_segments_mut()
                    .expect("Azure DevOps URL supports path segments");
                path_segments.extend(self.owner.split('/'));
                path_segments.push("_git");
                path_segments.push(&self.repo);
            }
            return clone_url.into();
        }
        format!(
            "https://{}/{}/{}.git",
            self.code_forge.map(CodeForge::host).unwrap_or(""),
            self.owner,
            self.repo
        )
    }
}

/// Converts a legacy GitHub repository into the provider-neutral representation.
impl From<&GithubRepo> for SourceRepo {
    fn from(repo: &GithubRepo) -> Self {
        Self::new(CodeForge::GitHub, repo.owner.clone(), repo.repo.clone())
    }
}
/// Formats the forge-relative repository path.
impl fmt::Display for SourceRepo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.owner, self.repo)
    }
}

/// Runtime configuration snapshot for agent execution.
///
/// This is the merged/resolved config used when spawning or running an agent.
/// It combines settings from config files and CLI args.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct AgentConfigSnapshot {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub experimental: Option<serde_json::Map<String, serde_json::Value>>,
    /// Config name for searchability/traceability.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub environment_id: Option<String>,
    /// Runner ID (JsonRunner GSO) used to override the environment's compute
    /// config (docker image, instance shape, setup commands).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runner_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_prompt: Option<String>,
    /// MCP server configuration map (unwrapped; no `mcpServers` wrapper).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mcp_servers: Option<serde_json::Map<String, serde_json::Value>>,
    /// Profile ID for local agent runs. This configures the terminal session
    /// with the specified execution profile. Only used for local runs, not cloud runs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile_id: Option<String>,
    /// Self-hosted worker ID that should execute this task.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worker_host: Option<String>,
    /// Skill spec to use as the base prompt for the agent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skill_spec: Option<String>,
    /// Whether computer use is enabled for this agent run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub computer_use_enabled: Option<bool>,
    /// Execution harness for the agent run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub harness: Option<HarnessConfig>,
    /// Authentication secrets for third-party harnesses.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub harness_auth_secrets: Option<HarnessAuthSecretsConfig>,
    /// Extra repositories the worker should clone in addition to the environment's repos.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub additional_source_repos: Option<Vec<SourceRepo>>,
}

/// Configuration for a third-party execution harness.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct HarnessConfig {
    /// The harness type, e.g. [`Harness::Claude`].
    #[serde(
        rename = "type",
        serialize_with = "serialize_harness",
        deserialize_with = "deserialize_harness"
    )]
    pub harness_type: Harness,
    /// The model to use with this harness. None means use the harness default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_id: Option<String>,
    /// Optional reasoning level for harnesses that support it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning_level: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct HarnessModelConfig {
    pub model_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning_level: Option<String>,
}

impl HarnessConfig {
    /// Builds a harness config from just the harness type.
    pub fn from_harness_type(harness_type: Harness) -> Self {
        Self {
            harness_type,
            model_id: None,
            reasoning_level: None,
        }
    }

    pub fn model_config(&self) -> Option<HarnessModelConfig> {
        self.model_id
            .as_ref()
            .filter(|id| !id.is_empty())
            .map(|model_id| HarnessModelConfig {
                model_id: model_id.clone(),
                reasoning_level: self.reasoning_level.clone(),
            })
    }
}

fn serialize_harness<S: Serializer>(harness: &Harness, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(harness.config_name())
}

fn deserialize_harness<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Harness, D::Error> {
    let name = String::deserialize(deserializer)?;
    Ok(Harness::from_config_name(&name).unwrap_or_else(|| {
        log::warn!("Unknown harness config name: {name:?}; treating as Unknown");
        Harness::Unknown
    }))
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct HarnessAuthSecretsConfig {
    /// Name of a managed secret for Claude Code harness authentication.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub claude_auth_secret_name: Option<String>,
    /// Name of a managed secret for Codex harness authentication.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub codex_auth_secret_name: Option<String>,
}

impl AgentConfigSnapshot {
    /// Returns true if this config is empty (no options are set).
    pub fn is_empty(&self) -> bool {
        let Self {
            experimental,
            name,
            environment_id,
            runner_id,
            model_id,
            base_prompt,
            mcp_servers,
            profile_id,
            worker_host,
            skill_spec,
            computer_use_enabled,
            harness,
            harness_auth_secrets,
            additional_source_repos,
        } = self;

        experimental.is_none()
            && name.is_none()
            && environment_id.is_none()
            && runner_id.is_none()
            && model_id.is_none()
            && base_prompt.is_none()
            && mcp_servers.is_none()
            && profile_id.is_none()
            && worker_host.is_none()
            && skill_spec.is_none()
            && computer_use_enabled.is_none()
            && harness.is_none()
            && harness_auth_secrets.is_none()
            && additional_source_repos.is_none()
    }
}
