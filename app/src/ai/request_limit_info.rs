//! Local rate-limit info types for direct-backend AI responses.
//!
//! The Warp-cloud billing queries that used to populate these are gone; the
//! direct backend fills them with unlimited BYO values so downstream
//! rate-limit UI doesn't surface phantom credit limits.
use serde::{Deserialize, Serialize};
use warp_core::ServerTimestamp;

#[derive(Copy, Clone, Debug, Serialize, Deserialize)]
pub enum RequestLimitRefreshDuration {
    Weekly,
    Monthly,
    EveryTwoWeeks,
}

/// The current rate limit info in effect for this client.
#[derive(Copy, Clone, Debug, Serialize, Deserialize)]
pub struct RequestLimitInfo {
    pub limit: usize,
    pub num_requests_used_since_refresh: usize,
    /// The server's `includedUsageCents`: the included monthly allowance in US cents, when it
    /// sends one. No surface in this build renders usage in dollars, so the figure is carried
    /// but never displayed.
    #[serde(default)]
    pub included_usage_cents: Option<f64>,
    /// The server's `usageCentsUsedSinceLastRefresh`: how much of the included allowance has
    /// been used, in US cents, when it sends one.
    #[serde(default)]
    pub usage_cents_used_since_last_refresh: Option<f64>,
    pub next_refresh_time: ServerTimestamp,
    pub is_unlimited: bool,
    pub request_limit_refresh_duration: RequestLimitRefreshDuration,
    pub is_unlimited_voice: bool,
    #[serde(default)]
    pub voice_request_limit: usize,
    #[serde(default)]
    pub voice_requests_used_since_last_refresh: usize,
    #[serde(default)]
    pub is_unlimited_codebase_indices: bool,
    #[serde(default)]
    pub max_codebase_indices: usize,
    #[serde(default)]
    pub max_files_per_repo: usize,
    #[serde(default)]
    pub embedding_generation_batch_size: usize,
}

fn default_voice_requests_limit() -> usize {
    10000
}

impl Default for RequestLimitInfo {
    fn default() -> Self {
        Self {
            limit: 150,
            num_requests_used_since_refresh: 0,
            included_usage_cents: None,
            usage_cents_used_since_last_refresh: None,
            next_refresh_time: ServerTimestamp::new(
                chrono::Utc::now() + chrono::Duration::days(30),
            ),
            is_unlimited: false,
            request_limit_refresh_duration: RequestLimitRefreshDuration::Monthly,
            is_unlimited_voice: false,
            voice_request_limit: default_voice_requests_limit(),
            voice_requests_used_since_last_refresh: 0,
            is_unlimited_codebase_indices: false,
            max_codebase_indices: 3,
            max_files_per_repo: 5000,
            embedding_generation_batch_size: 100,
        }
    }
}

pub struct CodebaseContextUsageLimit {
    pub max_files_per_repo: usize,
    pub max_indices_allowed: Option<usize>,
    pub embedding_generation_batch_size: usize,
}
