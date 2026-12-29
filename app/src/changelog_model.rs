use std::collections::HashMap;
use std::fmt;
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{Context as _, Result, bail};
use channel_versions::{Changelog, MarkdownSection};
use chrono::DateTime;
use itertools::Itertools;
use markdown_parser::{FormattedText, parse_markdown};
use serde::Deserialize;
use warpui::assets::asset_cache::{AssetCache, AssetSource};
use warpui::image_cache::ImageType;
use warpui::{Entity, ModelContext, SingletonEntity};

use crate::channel::{Channel, ChannelState};
use crate::features::{FeatureFlag, PREVIEW_FLAGS};

pub struct ChangelogModel {
    pub changelog: ChangelogState,
    pub parsed_changelog: HashMap<String, FormattedText>,
    pub oz_updates: Vec<FormattedText>,
    pub image: Option<AssetSource>,
}

impl ChangelogModel {
    pub fn new() -> Self {
        Self {
            changelog: ChangelogState::None,
            parsed_changelog: HashMap::new(),
            oz_updates: Vec::new(),
            image: None,
        }
    }

    pub fn check_for_changelog(
        &mut self,
        request_type: ChangelogRequestType,
        ctx: &mut ModelContext<Self>,
    ) {
        match &self.changelog {
            ChangelogState::Some(changelog) => {
                // Don't refetch the changelog if we already have it
                ctx.notify();
                ctx.emit(Event::ChangelogRequestComplete {
                    request_type,
                    changelog: changelog.clone(),
                });
            }
            ChangelogState::Pending => {
                // There is already a request pending, so no-op while we wait for the response
            }
            ChangelogState::None => {
                self.changelog = ChangelogState::Pending;
                let _ = ctx.spawn(
                    async move { (request_type, fetch_changelog_from_github_releases().await) },
                    Self::handle_changelog_check,
                );
            }
        }
    }

    fn handle_changelog_check(
        &mut self,
        (request_type, changelog): (
            ChangelogRequestType,
            Result<Option<Changelog>, anyhow::Error>,
        ),
        ctx: &mut ModelContext<Self>,
    ) {
        match changelog {
            Ok(Some(changelog)) => {
                if FeatureFlag::OzChangelogUpdates.is_enabled() {
                    self.oz_updates = changelog
                        .oz_updates
                        .iter()
                        .filter_map(|update_markdown| parse_markdown(update_markdown).ok())
                        .collect();
                }
                self.changelog = ChangelogState::Some(changelog.clone());
                self.maybe_add_changelog_sections();
                self.parse_changelog_markdown();
                ctx.notify();
                ctx.emit(Event::ChangelogRequestComplete {
                    request_type,
                    changelog,
                });
                // If the image URL is empty, we just log info and don't try to fetch any image
                self.fetch_changelog_image(ctx);
            }
            Ok(None) => {
                self.changelog = ChangelogState::None;
                log::info!("No changelog found for current version and channel");
                ctx.emit(Event::ChangelogRequestFailed { request_type });
            }
            Err(e) => {
                self.changelog = ChangelogState::None;
                log::warn!("Error checking for changelog {e:?}");
                ctx.emit(Event::ChangelogRequestFailed { request_type });
            }
        }
    }

    fn fetch_changelog_image(&mut self, ctx: &mut ModelContext<Self>) {
        let ChangelogState::Some(changelog) = &self.changelog else {
            return;
        };

        let Some(image_url) = changelog.image_url.as_ref() else {
            return;
        };

        let source = asset_cache::url_source(image_url);

        // By starting the fetch eagerly, we try to reduce the amount of time the changelog needs to render prior to
        // the image being available.
        AssetCache::as_ref(ctx).load_asset::<ImageType>(source.clone());

        self.image = Some(source);
    }

    /// Modifies the set of sections in the changelog, if necessary.
    fn maybe_add_changelog_sections(&mut self) {
        let markdown_sections = match &mut self.changelog {
            ChangelogState::Some(changelog) => &mut changelog.markdown_sections,
            _ => return,
        };

        // For WarpPreview, add a section at the beginning describing
        // preview-exclusive flags.
        if ChannelState::channel() == Channel::Preview && !PREVIEW_FLAGS.is_empty() {
            let preview_flags_vec: Vec<String> = PREVIEW_FLAGS
                .iter()
                .filter_map(|flag| flag.flag_description().map(ToOwned::to_owned))
                .collect();

            let mut preview_flags_string = preview_flags_vec
                .iter()
                .map(|flag| format!("* ***Preview-exclusive***: {flag}"))
                .join("\n");
            preview_flags_string.push('\n');

            // Insert preview-exclusive features into the "New features" section (markdown_sections[0])
            if markdown_sections.is_empty() {
                markdown_sections.push(MarkdownSection {
                    title: ChangelogHeader::NewFeatures.to_string(),
                    markdown: preview_flags_string,
                });
            } else {
                markdown_sections[0]
                    .markdown
                    .insert_str(0, preview_flags_string.as_str());
            }
        }

        // If there are no sections at all, add a section clarifying that there
        // are no meaningful updates this release.
        if markdown_sections.is_empty() {
            markdown_sections.push(MarkdownSection {
                title: ChangelogHeader::NewFeatures.to_string(),
                markdown: "* No notable changes this release\n".to_owned(),
            });
            if ChannelState::channel() == Channel::Dev {
                markdown_sections[0].markdown.push_str("* *Don't forget to put changelog information in your PR description, if applicable!*\n");
            }
        } else if markdown_sections
            .iter()
            .all(|section| section.markdown.is_empty())
        {
            // Add this to the "New features" section (markdown_sections[0])
            "* No notable changes this release\n".clone_into(&mut markdown_sections[0].markdown);
            if ChannelState::channel() == Channel::Dev {
                markdown_sections[0].markdown.push_str("* *Don't forget to put changelog information in your PR description, if applicable!*\n");
            }
        }
    }

    fn parse_changelog_markdown(&mut self) {
        if let ChangelogState::Some(changelog) = &self.changelog {
            for markdown_section in &changelog.markdown_sections {
                if !markdown_section.markdown.is_empty()
                    && let Ok(parsed_markdown) = parse_markdown(markdown_section.markdown.as_str())
                {
                    self.parsed_changelog
                        .insert(markdown_section.title.clone(), parsed_markdown);
                }
            }
        }
    }

    pub fn is_check_pending(&self) -> bool {
        matches!(self.changelog, ChangelogState::Pending)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ChangelogHeader {
    NewFeatures,
    Improvements,
    BugFixes,
}

impl fmt::Display for ChangelogHeader {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            ChangelogHeader::NewFeatures => write!(f, "New features"),
            ChangelogHeader::Improvements => write!(f, "Improvements"),
            ChangelogHeader::BugFixes => write!(f, "Bug fixes"),
        }
    }
}

#[derive(Debug)]
pub enum Event {
    ChangelogRequestComplete {
        request_type: ChangelogRequestType,
        changelog: Changelog,
    },
    ChangelogRequestFailed {
        request_type: ChangelogRequestType,
    },
    ImageRequestComplete,
}

#[derive(Debug)]
pub enum ChangelogRequestType {
    WindowLaunch,
    UserAction,
}

pub enum ChangelogState {
    None,
    Pending,
    Some(Changelog),
}

impl Entity for ChangelogModel {
    type Event = Event;
}

impl SingletonEntity for ChangelogModel {}

// =============================================================================
// GitHub Releases fetch for the "What's New" panel.
// =============================================================================

/// GitHub repo whose releases the What's New panel reads. Baked at compile
/// time from `WARP_UPDATE_REPO`, so a fork that cannot publish to the default
/// repo can consume its own releases.
const UPDATE_REPO: &str = match option_env!("WARP_UPDATE_REPO") {
    Some(repo) => repo,
    None => "Heartcoolman/warp-cn",
};

fn api_releases_latest_url() -> String {
    format!("https://api.github.com/repos/{UPDATE_REPO}/releases/latest")
}

const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);
const USER_AGENT: &str = "warp-cn-update-check/0.1";
const ACCEPT_HEADER: &str = "application/vnd.github+json";

/// Cache lifetime for the GitHub token lookup. A token is a filesystem read
/// plus, at worst, a `gh` subprocess, so cache the result instead of
/// re-resolving per request.
const TOKEN_CACHE_TTL: Duration = Duration::from_secs(15 * 60);
/// Long enough that a machine with no token at all stops paying the `gh`
/// probe on every request, short enough that a `gh auth login` in the same
/// session is picked up.
const TOKEN_MISS_TTL: Duration = Duration::from_secs(60 * 60);

static TOKEN_CACHE: Mutex<Option<CachedToken>> = Mutex::new(None);

#[derive(Clone)]
struct CachedToken {
    token: Option<String>,
    resolved_at_secs: u64,
}

#[derive(Deserialize)]
struct GithubRelease {
    tag_name: String,
    #[serde(default)]
    body: String,
    #[serde(default)]
    published_at: Option<String>,
}

/// Trimmed view of a release used by the in-app "What's New" panel.
/// Decoupled from `GithubRelease` so the public surface stays stable
/// even if the GitHub schema we deserialize evolves.
#[derive(Clone, Debug)]
struct ReleaseNotes {
    pub tag: String,
    pub body: String,
    /// RFC 3339 timestamp from the GitHub Releases payload. Left as an
    /// `Option<String>` so the caller owns parsing.
    pub published_at: Option<String>,
}

/// Fetches the latest release notes from the fork's GitHub Releases.
///
/// Uses a fresh `reqwest::Client` rather than the shared http client: the
/// shared client injects Warp telemetry headers on every native request,
/// which we must not leak to a third-party host like api.github.com.
async fn fetch_release_notes() -> Result<ReleaseNotes> {
    let client = reqwest::Client::builder()
        .timeout(REQUEST_TIMEOUT)
        .build()
        .context("Failed to construct reqwest client")?;
    let request = github_request(&client, &api_releases_latest_url()).await;
    let release: GithubRelease = request
        .send()
        .await
        .context("Failed to fetch latest GitHub release")?
        .error_for_status()
        .context("GitHub latest release request failed")?
        .json()
        .await
        .context("Failed to parse latest GitHub release response")?;

    if release.tag_name.is_empty() {
        bail!("GitHub release missing tag_name");
    }

    Ok(ReleaseNotes {
        tag: release.tag_name,
        body: release.body,
        published_at: release.published_at,
    })
}

/// warp-cn changelog source: pulls the latest release body (markdown) from
/// the fork's GitHub Releases and adapts it into the existing [`Changelog`]
/// shape, so the same `ChangelogModel` / view path renders it without further
/// code changes.
async fn fetch_changelog_from_github_releases() -> Result<Option<Changelog>> {
    let notes = match fetch_release_notes().await {
        Ok(notes) => notes,
        Err(err) => {
            // Treat a fetch failure as "no changelog" rather than an error,
            // so the panel falls back to its existing empty/error state
            // instead of crashing the model.
            log::warn!("warp-cn: GitHub release notes fetch failed: {err:#}");
            return Ok(None);
        }
    };

    // Use the Unix epoch as a deterministic sentinel when the GitHub payload
    // omits `published_at` or it fails to parse. We deliberately avoid
    // `Utc::now()` here: the panel displays this date, and "today" would
    // shift each time the user reopens the panel — confusing for a release
    // that's actually weeks old. `/releases/latest` almost always carries
    // `published_at`, so this fallback is rare in practice.
    let date = notes
        .published_at
        .as_deref()
        .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
        .unwrap_or_else(|| {
            DateTime::parse_from_rfc3339("1970-01-01T00:00:00Z")
                .expect("hardcoded RFC3339 epoch must parse")
        });

    // Pass an empty `Vec` when the release body is missing so
    // `ChangelogModel::maybe_add_changelog_sections` injects its existing
    // "No notable changes this release" fallback — keeps the empty-state
    // wording consistent across channels rather than echoing the same
    // string here.
    let body = notes.body.trim();
    let markdown_sections = if body.is_empty() {
        Vec::new()
    } else {
        vec![MarkdownSection {
            title: "New features".to_string(),
            markdown: body.to_string(),
        }]
    };

    log::info!(
        "warp-cn: loaded changelog from GitHub release {}",
        notes.tag
    );

    Ok(Some(Changelog {
        date,
        sections: Vec::new(),
        markdown_sections,
        image_url: None,
        oz_updates: Vec::new(),
        tui_updates: Vec::new(),
    }))
}

/// Builds a GET against the fork's GitHub API with UA / Accept / optional token.
async fn github_request(client: &reqwest::Client, url: &str) -> reqwest::RequestBuilder {
    let mut request = client
        .get(url)
        .header(reqwest::header::USER_AGENT, USER_AGENT)
        .header(reqwest::header::ACCEPT, ACCEPT_HEADER);
    if let Some(token) = resolve_github_token().await {
        request = request.header(reqwest::header::AUTHORIZATION, format!("Bearer {token}"));
    }
    request
}

/// Resolves a GitHub token, memoized for [`TOKEN_CACHE_TTL`] (or
/// [`TOKEN_MISS_TTL`] when no token exists) so a request fan-out pays for the
/// lookup once.
async fn resolve_github_token() -> Option<String> {
    let resolved_at_secs = now_secs();
    if let Ok(cache) = TOKEN_CACHE.lock()
        && let Some(entry) = cache.as_ref()
    {
        let ttl = if entry.token.is_some() {
            TOKEN_CACHE_TTL
        } else {
            TOKEN_MISS_TTL
        };
        if resolved_at_secs.saturating_sub(entry.resolved_at_secs) < ttl.as_secs() {
            return entry.token.clone();
        }
    }

    let token = lookup_github_token().await;
    if let Ok(mut cache) = TOKEN_CACHE.lock() {
        *cache = Some(CachedToken {
            token: token.clone(),
            resolved_at_secs,
        });
    }
    token
}

/// Precedence: explicit env token, then gh's hosts.yml, then the gh CLI.
/// Env goes first so it can override a stale gh login without editing files;
/// the CLI goes last because a macOS `gh auth login` keeps its token in the
/// keychain, which only gh itself can read.
async fn lookup_github_token() -> Option<String> {
    for var in ["GH_TOKEN", "GITHUB_TOKEN"] {
        if let Some(token) = std::env::var(var).ok().filter(|token| !token.is_empty()) {
            return Some(token);
        }
    }

    for path in gh_hosts_yaml_paths() {
        if let Some(token) = parse_gh_hosts_yaml(&path) {
            return Some(token);
        }
    }

    read_gh_auth_token().await
}

fn gh_hosts_yaml_paths() -> Vec<std::path::PathBuf> {
    // gh CLI stores its config at `~/.config/gh/hosts.yml` on every platform
    // (XDG-style), not at `dirs::config_dir()/gh/...` — which on macOS resolves
    // to `~/Library/Application Support/gh/`, where gh never writes. `$GH_CONFIG_DIR`
    // wins, then `$XDG_CONFIG_HOME`, then the home default, then `dirs::config_dir()`.
    let mut candidates: Vec<std::path::PathBuf> = Vec::with_capacity(4);
    if let Some(dir) = std::env::var("GH_CONFIG_DIR")
        .ok()
        .filter(|dir| !dir.is_empty())
    {
        candidates.push(std::path::PathBuf::from(dir).join("hosts.yml"));
    }
    if let Some(xdg) = std::env::var("XDG_CONFIG_HOME")
        .ok()
        .filter(|xdg| !xdg.is_empty())
    {
        candidates.push(std::path::PathBuf::from(xdg).join("gh").join("hosts.yml"));
    }
    if let Some(home) = dirs::home_dir() {
        candidates.push(home.join(".config").join("gh").join("hosts.yml"));
    }
    if let Some(cfg) = dirs::config_dir() {
        candidates.push(cfg.join("gh").join("hosts.yml"));
    }
    candidates
}

#[cfg(not(target_family = "wasm"))]
async fn read_gh_auth_token() -> Option<String> {
    let gh = gh_executable()?;
    let output = command::r#async::Command::new(gh)
        .arg("auth")
        .arg("token")
        .output()
        .await
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let token = String::from_utf8_lossy(&output.stdout).trim().to_string();
    (!token.is_empty()).then_some(token)
}

#[cfg(target_family = "wasm")]
async fn read_gh_auth_token() -> Option<String> {
    None
}

/// A Finder-launched `.app` does not inherit the shell's `PATH`, so probe the
/// usual install locations when the `PATH` lookup comes up empty.
#[cfg(not(target_family = "wasm"))]
fn gh_executable() -> Option<std::path::PathBuf> {
    if let Some(gh) = warp_util::path::resolve_executable("gh") {
        return Some(gh.into_owned());
    }
    ["/opt/homebrew/bin/gh", "/usr/local/bin/gh"]
        .into_iter()
        .map(std::path::PathBuf::from)
        .find(|path| path.exists())
}

fn parse_gh_hosts_yaml(path: &std::path::Path) -> Option<String> {
    let contents = std::fs::read_to_string(path).ok()?;
    let hosts: serde_yaml::Value = serde_yaml::from_str(&contents).ok()?;
    let github = hosts.get("github.com")?;
    if let Some(token) = github.get("oauth_token").and_then(|v| v.as_str()) {
        if !token.is_empty() {
            return Some(token.to_string());
        }
    }
    let (_, first_user) = github.get("users")?.as_mapping()?.into_iter().next()?;
    first_user
        .get("oauth_token")?
        .as_str()
        .filter(|s| !s.is_empty())
        .map(String::from)
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}
