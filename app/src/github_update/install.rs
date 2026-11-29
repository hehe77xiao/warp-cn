//! macOS auto-update installer (no Apple Developer ID required).
//!
//! Pipeline, on the Tokio runtime owned by `ctx.spawn`:
//!   1. Stage to a per-update directory under `paths::cache_dir()/updates/`.
//!   2. Download tarball + `.minisig` via `reqwest`. Files written by this
//!      process do not get the `com.apple.quarantine` xattr — that flag is
//!      only attached by LaunchServices/Finder/AirDrop, never by raw POSIX
//!      writes. This is the entire reason we can self-update without
//!      notarization.
//!   3. Verify the tarball against the build-time-baked
//!      `WARP_UPDATE_PUBKEY` (minisign Ed25519). Refuses to proceed if the
//!      key is missing — see [`super::GithubUpdateState::install_supported`].
//!   4. Extract via `/usr/bin/tar -xzf`. Tar does not propagate quarantine
//!      xattrs through extraction, so the new `.app` is xattr-clean even
//!      if a previous CI step touched the tarball.
//!   5. Defensively `xattr -dr com.apple.quarantine` and re-sign ad-hoc —
//!      bundle integrity sealing on macOS 12+ requires re-signing after
//!      any file-level rewrite.
//!   6. Hand off to a detached `/bin/sh` helper that waits for this PID
//!      to exit, swaps `INSTALL_PATH` ↔ `INSTALL_PATH.previous`, drops in
//!      the new bundle, strips quarantine again as a belt-and-braces
//!      step, and `open`s the new app.
//!   7. `std::process::exit(0)`.
//!
//! Refusal modes (each surfaces as `Err` → `GithubUpdateState::Error`):
//!   * Pubkey not baked → "this build cannot self-update".
//!   * Current binary is not inside a `.app` (e.g. `cargo run`) → refuse to
//!     trash the working tree.
//!   * Signature verification failure → never extract, never write.
//!   * Tar/codesign failure → leaves the prior install intact.
//!
//! Tarball download streams via `bytes_stream` and increments shared atomic
//! counters (`progress`, `total`) in chunk-sized steps. The companion ticker
//! in [`super::GithubUpdateState::schedule_progress_tick`] reads those atomics
//! every ~250 ms and reflects them into model state for the UI.

use std::fs;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context as _, Result, anyhow, bail};
use futures::StreamExt as _;
use minisign_verify::{PublicKey, Signature};
use warp_core::paths;

use super::InstallableRelease;

const REQUEST_TIMEOUT_SECS: u64 = 300; // tarballs ~ 50-150 MB; allow slow links
const USER_AGENT: &str = "warp-cn-update-install/0.1";

/// Staging root segment under `cache_dir()`, holding `<tag>/<unix-secs>` leaves.
const STAGING_ROOT_SEGMENT: &str = "updates";

/// Age past which a per-attempt staging dir is reclaimed. Each attempt holds a
/// 50-150 MB tarball plus an extracted `.app`, and nothing prunes them
/// otherwise. The detached helper's whole polling budget is 10 s, so this
/// leaves three orders of magnitude of margin for an in-flight swap.
const STAGING_MAX_AGE_SECS: u64 = 60 * 60;

pub(super) async fn run_install(
    target: InstallableRelease,
    progress: Arc<AtomicU64>,
    total: Arc<AtomicU64>,
) -> Result<()> {
    let pubkey_str = option_env!("WARP_UPDATE_PUBKEY")
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            anyhow!("this build was produced without WARP_UPDATE_PUBKEY; auto-update disabled")
        })?;
    let pubkey = PublicKey::from_base64(pubkey_str)
        .map_err(|e| anyhow!("invalid baked WARP_UPDATE_PUBKEY: {e}"))?;

    let install_path = current_app_bundle_path()
        .context("could not locate current .app bundle (running outside an .app?)")?;

    let staging = staging_dir(&target.tag)?;
    prune_staging_dirs(Some(&staging));
    let tarball = staging.join("warp.tar.gz");
    let sig = staging.join("warp.tar.gz.minisig");

    download_with_progress(&target.asset_url, &tarball, &progress, &total)
        .await
        .context("download tarball")?;
    // Signature is a few KB; progress UI stays at 100% during this brief step.
    download_simple(&target.sig_url, &sig)
        .await
        .context("download signature")?;

    verify_minisign(&pubkey, &tarball, &sig).context("minisign verification")?;

    let extracted = staging.join("ext");
    fs::create_dir_all(&extracted).context("create extract dir")?;
    run_cmd(
        "/usr/bin/tar",
        &[
            "-xzf",
            tarball.to_str().unwrap(),
            "-C",
            extracted.to_str().unwrap(),
        ],
    )
    .context("tar -xzf")?;

    let new_app = find_dot_app(&extracted).context("locate .app inside extracted tarball")?;

    // Defensive: tar should never carry com.apple.quarantine, but if a future
    // CI step pipes through a quarantining tool, this strips it. Errors are
    // ignored: missing xattr is the success path.
    let _ = run_cmd(
        "/usr/bin/xattr",
        &["-dr", "com.apple.quarantine", new_app.to_str().unwrap()],
    );

    // Re-seal ad-hoc signature. Without --deep on macOS 13+ this would warn,
    // but the warning is non-fatal and --deep is the only single-call form
    // that re-signs framework children too.
    run_cmd(
        "/usr/bin/codesign",
        &[
            "--force",
            "--deep",
            "--sign",
            "-",
            new_app.to_str().unwrap(),
        ],
    )
    .context("codesign --sign -")?;

    let helper = write_helper_script(&staging, std::process::id(), &new_app, &install_path)
        .context("write helper script")?;

    Command::new("/bin/sh")
        .arg(&helper)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .stdin(Stdio::null())
        .spawn()
        .context("spawn helper")?;

    // Yield enough time for the helper to start its kill -0 polling loop
    // before our PID dies, but not so long that the user notices a hang.
    std::thread::sleep(std::time::Duration::from_millis(300));
    log::info!("github_update: helper spawned, exiting current process for relaunch");
    std::process::exit(0);
}

fn staging_dir(tag: &str) -> Result<PathBuf> {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let dir = staging_dir_path(&paths::cache_dir(), tag, now);
    fs::create_dir_all(&dir).context("create staging dir")?;
    Ok(dir)
}

fn staging_root(cache_dir: &Path) -> PathBuf {
    cache_dir.join(STAGING_ROOT_SEGMENT)
}

/// Per-attempt subdir avoids collision if a prior failed attempt left partial
/// files behind. The per-tag root is reused so retries cluster.
fn staging_dir_path(cache_dir: &Path, tag: &str, now_secs: u64) -> PathBuf {
    staging_root(cache_dir)
        .join(sanitize_for_path(tag))
        .join(now_secs.to_string())
}

/// Reclaims staging dirs left by earlier attempts, including ones that exited
/// the process mid-install. `keep` protects the attempt currently in flight.
pub(crate) fn prune_staging_dirs(keep: Option<&Path>) {
    let cache_dir = paths::cache_dir();
    // An empty cache dir means `project_dirs()` is unset; never prune a
    // relative `updates/`.
    if cache_dir.as_os_str().is_empty() {
        return;
    }
    let root = staging_root(&cache_dir);
    let now_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let (removed, freed_bytes) = prune_staging_root(&root, now_secs, keep);
    if removed > 0 {
        log::info!(
            "github_update: pruned {removed} stale update staging dir(s), freed {} MB",
            freed_bytes / (1024 * 1024)
        );
    }
}

fn prune_staging_root(root: &Path, now_secs: u64, keep: Option<&Path>) -> (usize, u64) {
    let mut removed = 0usize;
    let mut freed_bytes = 0u64;

    let Ok(tags) = fs::read_dir(root) else {
        return (removed, freed_bytes);
    };
    for tag in tags.flatten() {
        let tag_dir = tag.path();
        let Ok(attempts) = fs::read_dir(&tag_dir) else {
            continue;
        };
        for attempt in attempts.flatten() {
            let attempt_dir = attempt.path();
            if !attempt_dir.is_dir() {
                continue;
            }
            if keep == Some(attempt_dir.as_path()) {
                continue;
            }
            if !is_stale_attempt(&attempt_dir, now_secs) {
                continue;
            }
            let freed = dir_size(&attempt_dir);
            match fs::remove_dir_all(&attempt_dir) {
                Ok(()) => {
                    removed += 1;
                    freed_bytes += freed;
                }
                Err(e) => log::debug!(
                    "github_update: failed to prune staging dir {}: {e}",
                    attempt_dir.display()
                ),
            }
        }
        // Only succeeds once every attempt under the tag is gone.
        let _ = fs::remove_dir(&tag_dir);
    }

    (removed, freed_bytes)
}

/// The leaf name of an attempt dir is its creation time in unix seconds.
fn is_stale_attempt(dir: &Path, now_secs: u64) -> bool {
    let created_from_name = dir
        .file_name()
        .and_then(|name| name.to_str())
        .and_then(|name| name.parse::<u64>().ok());

    match created_from_name {
        Some(created) => now_secs.saturating_sub(created) > STAGING_MAX_AGE_SECS,
        // `elapsed` (not `duration_since`) so a future-dated mtime from clock
        // skew errors out instead of panicking.
        None => fs::metadata(dir)
            .and_then(|metadata| metadata.modified())
            .ok()
            .and_then(|modified| modified.elapsed().ok())
            .is_some_and(|age| age.as_secs() > STAGING_MAX_AGE_SECS),
    }
}

fn dir_size(dir: &Path) -> u64 {
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    entries.flatten().fold(0u64, |total, entry| {
        let path = entry.path();
        if path.is_dir() {
            total + dir_size(&path)
        } else {
            total + entry.metadata().map(|m| m.len()).unwrap_or(0)
        }
    })
}

fn sanitize_for_path(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// Streams the response body to `dest` chunk-by-chunk, incrementing the
/// shared `progress` counter and (once) writing `Content-Length` into
/// `total`. The model-side ticker reads both atomics to drive the UI %.
async fn download_with_progress(
    url: &str,
    dest: &Path,
    progress: &Arc<AtomicU64>,
    total: &Arc<AtomicU64>,
) -> Result<()> {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(REQUEST_TIMEOUT_SECS))
        .build()
        .context("reqwest client")?;
    let resp = client
        .get(url)
        .header(reqwest::header::USER_AGENT, USER_AGENT)
        .send()
        .await
        .with_context(|| format!("GET {url}"))?
        .error_for_status()
        .with_context(|| format!("status {url}"))?;

    if let Some(len) = resp.content_length() {
        total.store(len, Ordering::SeqCst);
    }

    let mut file = fs::File::create(dest).with_context(|| format!("create {}", dest.display()))?;
    let mut stream = resp.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.with_context(|| format!("read body chunk {url}"))?;
        file.write_all(&chunk)
            .with_context(|| format!("write {}", dest.display()))?;
        progress.fetch_add(chunk.len() as u64, Ordering::SeqCst);
    }
    Ok(())
}

/// One-shot download for tiny files (signature, etc.) where progress UX is
/// not worth the extra plumbing.
async fn download_simple(url: &str, dest: &Path) -> Result<()> {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(REQUEST_TIMEOUT_SECS))
        .build()
        .context("reqwest client")?;
    let bytes = client
        .get(url)
        .header(reqwest::header::USER_AGENT, USER_AGENT)
        .send()
        .await
        .with_context(|| format!("GET {url}"))?
        .error_for_status()
        .with_context(|| format!("status {url}"))?
        .bytes()
        .await
        .with_context(|| format!("body {url}"))?;
    fs::write(dest, &bytes).with_context(|| format!("write {}", dest.display()))?;
    Ok(())
}

fn verify_minisign(pubkey: &PublicKey, file: &Path, sig: &Path) -> Result<()> {
    let sig_text = fs::read_to_string(sig).context("read sig file")?;
    let sig = Signature::decode(&sig_text).map_err(|e| anyhow!("decode signature: {e}"))?;
    let bytes = fs::read(file).context("read file for verify")?;
    pubkey
        .verify(&bytes, &sig, false)
        .map_err(|e| anyhow!("signature verification failed: {e}"))?;
    Ok(())
}

/// Walks up from `current_exe` to find the enclosing `.app` directory.
/// Returns `Err` if the binary lives outside any bundle (e.g. `cargo run`),
/// which is the correct behavior — we refuse to overwrite a developer's
/// working tree as a "release".
fn current_app_bundle_path() -> Result<PathBuf> {
    let exe = std::env::current_exe().context("current_exe")?;
    let exe = exe.canonicalize().unwrap_or(exe);
    for ancestor in exe.ancestors() {
        if ancestor
            .extension()
            .map(|e| e.eq_ignore_ascii_case("app"))
            .unwrap_or(false)
        {
            return Ok(ancestor.to_path_buf());
        }
    }
    bail!("current_exe {} is not inside a .app bundle", exe.display())
}

fn find_dot_app(dir: &Path) -> Result<PathBuf> {
    for entry in fs::read_dir(dir).context("read_dir extract dir")? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir()
            && path
                .extension()
                .map(|e| e.eq_ignore_ascii_case("app"))
                .unwrap_or(false)
        {
            return Ok(path);
        }
    }
    bail!("no .app bundle found in {}", dir.display())
}

fn run_cmd(program: &str, args: &[&str]) -> Result<()> {
    let output = Command::new(program)
        .args(args)
        .output()
        .with_context(|| format!("spawn {program}"))?;
    if !output.status.success() {
        bail!(
            "{program} {args:?} failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    Ok(())
}

/// Writes the self-replace helper to disk. Crucial properties:
///   * Polls the parent PID with `kill -0` rather than sleeping a fixed
///     duration; works regardless of how long shutdown takes.
///   * Caps the wait at 50 × 0.2s = 10s; if the parent hangs, we don't
///     leave a zombie helper running forever.
///   * Backs up the prior install to `.previous` so a broken upgrade can
///     be rolled back manually; cleared by [`super::cleanup_previous`] on
///     the next successful boot.
///   * `xattr -dr` runs again post-move as belt-and-braces against any
///     OS-level quarantine attribution we missed.
fn write_helper_script(
    dir: &Path,
    parent_pid: u32,
    new_app: &Path,
    install_path: &Path,
) -> Result<PathBuf> {
    let helper = dir.join("apply_update.sh");
    let script = format!(
        r#"#!/bin/sh
set -u
PARENT={parent_pid}
NEW={new_app}
INSTALL={install_path}

# Wait up to 10s for the parent (running app) to exit.
i=0
while kill -0 "$PARENT" 2>/dev/null && [ "$i" -lt 50 ]; do
    sleep 0.2
    i=$((i+1))
done

PREV="${{INSTALL}}.previous"
rm -rf "$PREV" 2>/dev/null || true
if [ -d "$INSTALL" ]; then
    mv "$INSTALL" "$PREV" || exit 1
fi
mv "$NEW" "$INSTALL" || {{
    # Roll back if the swap failed (e.g. cross-device). Best-effort.
    if [ -d "$PREV" ]; then
        mv "$PREV" "$INSTALL" 2>/dev/null || true
    fi
    exit 1
}}

xattr -dr com.apple.quarantine "$INSTALL" 2>/dev/null || true
open "$INSTALL"
"#,
        parent_pid = parent_pid,
        new_app = shell_quote(new_app),
        install_path = shell_quote(install_path),
    );
    let mut f = fs::File::create(&helper).context("create helper script")?;
    f.write_all(script.as_bytes()).context("write helper")?;
    f.set_permissions(fs::Permissions::from_mode(0o755))
        .context("chmod +x helper")?;
    Ok(helper)
}

fn shell_quote(p: &Path) -> String {
    // POSIX-safe single-quote escaping: ' becomes '\''.
    let s = p.to_string_lossy();
    let escaped = s.replace('\'', r"'\''");
    format!("'{escaped}'")
}

/// Best-effort cleanup of the previous-install rollback copy and of stale
/// per-attempt staging dirs, called from app startup once the new version has
/// booted successfully.
pub(crate) fn cleanup_previous() {
    // Runs before the bundle lookup: an app launched outside a bundle (a dev
    // build) still needs its staging dirs reclaimed.
    prune_staging_dirs(None);

    let Ok(install_path) = current_app_bundle_path() else {
        return;
    };
    let mut previous = install_path.into_os_string();
    previous.push(".previous");
    let previous: PathBuf = previous.into();
    if previous.exists() {
        match fs::remove_dir_all(&previous) {
            Ok(()) => log::info!(
                "github_update: removed rollback copy {}",
                previous.display()
            ),
            Err(e) => log::debug!(
                "github_update: failed to remove rollback copy {}: {e}",
                previous.display()
            ),
        }
    }
}

#[cfg(test)]
#[path = "install_tests.rs"]
mod tests;
