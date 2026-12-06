//! Managed auth-secret support for harness runs.
use warp_cli::agent::Harness;

/// True for harnesses whose runs can be configured with a managed auth secret.
pub fn harness_supports_managed_auth_secret(harness: Harness) -> bool {
    matches!(harness, Harness::Claude | Harness::Codex)
}
