//! Local AI availability gating.
//!
//! The Warp-cloud credit waterfall (request-limit info and credit-availability
//! queries) is gone: interactive AI runs on user-configured direct-backend
//! credentials, so availability reduces to whether a local BYO path is usable.
use ai::api_keys::ApiKeyManager;
use warpui::{AppContext, SingletonEntity};

pub fn has_local_ai_available(ctx: &AppContext) -> bool {
    let api_keys = ApiKeyManager::as_ref(ctx);
    let has_provider_key = api_keys.keys().provider_key_count() > 0
        || api_keys.has_grok_subscription()
        || api_keys.has_chatgpt_subscription();
    if crate::plan::policy::is_byo_api_key_enabled(ctx)
        && crate::plan::policy::are_member_byo_keys_allowed()
        && has_provider_key
    {
        return true;
    }
    let has_custom_endpoint_key = api_keys
        .custom_endpoints()
        .iter()
        .any(|endpoint| !endpoint.api_key.trim().is_empty());
    if crate::plan::policy::is_byo_endpoint_enabled(ctx)
        && crate::plan::policy::are_member_byo_endpoints_allowed()
        && has_custom_endpoint_key
    {
        return true;
    }
    // Direct-backend mode resolves providers through its own config/env/custom-endpoint
    // slots, which the BYO checks above don't cover.
    crate::server::direct_backend::has_resolvable_provider(ctx)
}
