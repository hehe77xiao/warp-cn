//! warp-cn fork: thin dispatch layer that lets `ServerApi` short-circuit AI
//! requests to a user-configured LLM provider instead of Warp cloud.
//!
//! The configuration (per-provider base_url + model_id + active provider) is
//! owned by `ai::direct_backend::DirectBackendConfig`; the secret keys are
//! owned by `ai::api_keys::ApiKeyManager`. This module only assembles them
//! into a request-time [`LlmBackend`] and exposes [`active_backend`] for the
//! three GraphQL AI methods on `ServerApi` to early-return through.
//!
//! Stream-bearing endpoints (`generate_multi_agent_output`) are wired in M4.

pub mod anthropic;
pub mod common;
pub mod computer_use_adapter;
pub mod gemini;
pub mod model_catalog;
pub mod multi_agent;
pub mod openai;

use std::sync::Arc;

use ai::api_keys::{ApiKeyManager, CustomEndpoint, CustomEndpointModel, CustomEndpointSchema};
use ai::direct_backend::{DirectBackendConfig, DirectProviderKind, ProviderOverrides};
use async_trait::async_trait;
use warp_core::features::FeatureFlag;
use warpui::{AppContext, SingletonEntity};

use crate::ai_assistant::requests::GenerateDialogueResult;
use crate::ai_assistant::utils::TranscriptPart;
use crate::ai_assistant::{AIGeneratedCommand, GenerateCommandsFromNaturalLanguageError};
use crate::server::direct_backend::common::NextCommandPrompt;
use crate::server::server_api::generated_command_metadata::{
    GeneratedCommandMetadata, GeneratedCommandMetadataError,
};

/// Resolved provider configuration ready to be sent on the wire.
#[derive(Debug, Clone)]
pub struct ResolvedProvider {
    pub kind: DirectProviderKind,
    pub api_key: String,
    pub base_url: String,
    pub model_id: String,
}

/// Trait every provider client implements. Mirrors the simple LLM endpoints
/// used by the agent SDK plus next-command prediction; multi-agent streaming is
/// handled separately so providers without tool-calling support (or M2-only
/// setups) can opt out.
#[cfg_attr(not(target_family = "wasm"), async_trait)]
#[cfg_attr(target_family = "wasm", async_trait(?Send))]
pub trait LlmBackend: Send + Sync + 'static {
    async fn generate_dialogue_answer(
        &self,
        transcript: Vec<TranscriptPart>,
        prompt: String,
    ) -> anyhow::Result<GenerateDialogueResult>;

    async fn generate_commands_from_natural_language(
        &self,
        prompt: String,
    ) -> Result<Vec<AIGeneratedCommand>, GenerateCommandsFromNaturalLanguageError>;

    async fn generate_metadata_for_command(
        &self,
        command: String,
    ) -> Result<GeneratedCommandMetadata, GeneratedCommandMetadataError>;

    /// Predicts the single next shell command from locally-assembled context.
    /// Returns the raw command text; the caller applies the prefix and shape
    /// checks that decide whether the suggestion is usable.
    async fn predict_next_command(&self, prompt: NextCommandPrompt) -> anyhow::Result<String>;
}

/// Returns the active backend, or `None` if Direct mode can't be assembled
/// (no compile-time feature, no runtime flag, or no credentials anywhere).
///
/// Resolution order:
///   1. `DirectBackendConfig` (settings-page UI: per-provider Base URL +
///      optional API key overrides) merged with `ApiKeyManager` keys.
///   2. `WARP_CN_*` env vars (headless / dev / QA entry point).
///
/// Active provider is auto-derived: whichever key in `ApiKeyManager` (or the
/// `DirectBackendConfig` override) is non-empty wins, in priority order
/// Anthropic > OpenAI > Gemini. The settings UI no longer needs a master
/// toggle or "Set Active" button — having a key implies "use it".
pub fn active_backend(ctx: &AppContext) -> Option<Arc<dyn LlmBackend>> {
    if !FeatureFlag::DirectLlmBackend.is_enabled() {
        return None;
    }
    let config = DirectBackendConfig::as_ref(ctx);
    let api_keys = ApiKeyManager::as_ref(ctx);
    let resolved = resolve(config, api_keys).or_else(resolve_from_env)?;
    instantiate(resolved)
}

/// Cheap probe for whether [`active_backend`] would succeed. It resolves the
/// provider config and keys without building an HTTP client, so it is safe to
/// call from per-keystroke paths like keymap context.
pub fn has_resolvable_provider(ctx: &AppContext) -> bool {
    if !FeatureFlag::DirectLlmBackend.is_enabled() {
        return false;
    }
    let config = DirectBackendConfig::as_ref(ctx);
    let api_keys = ApiKeyManager::as_ref(ctx);
    resolve(config, api_keys).is_some()
        || resolve_from_env().is_some()
        || resolve_any_custom_endpoint(api_keys.custom_endpoints()).is_some()
}

/// Provider for the user-triggered command prediction, which is allowed to use
/// a Custom Endpoint (unlike the ambient [`active_backend`], kept to the
/// Direct-backend slots for the dialogue/commands endpoints).
///
/// `selected_model` is the Settings → AI → prediction-model picker value: a
/// Custom Endpoint model's `config_key` selects that endpoint's URL, key and
/// wire slug; any other id is sent as the model slug of the ambient provider.
/// With no selection the ambient provider wins and a Custom Endpoint is the
/// last resort, so an endpoint-only setup predicts without picking a model.
pub fn active_backend_for_prediction(
    ctx: &AppContext,
    selected_model: Option<&str>,
) -> Option<Arc<dyn LlmBackend>> {
    if !FeatureFlag::DirectLlmBackend.is_enabled() {
        return None;
    }
    let config = DirectBackendConfig::as_ref(ctx);
    let api_keys = ApiKeyManager::as_ref(ctx);
    let endpoints = api_keys.custom_endpoints();

    let provider = match selected_model
        .map(str::trim)
        .filter(|model| !model.is_empty())
    {
        Some(model) => resolve_custom_endpoint_for_config_key(endpoints, model).or_else(|| {
            ambient_provider(config, api_keys, endpoints).map(|provider| ResolvedProvider {
                model_id: model.to_owned(),
                ..provider
            })
        })?,
        None => ambient_provider(config, api_keys, endpoints)?,
    };

    instantiate(provider)
}

/// Ambient provider: Direct-backend slots, then the `WARP_CN_*` env vars, then
/// the first usable Custom Endpoint.
fn ambient_provider(
    config: &DirectBackendConfig,
    api_keys: &ApiKeyManager,
    endpoints: &[CustomEndpoint],
) -> Option<ResolvedProvider> {
    resolve(config, api_keys)
        .or_else(resolve_from_env)
        .or_else(|| resolve_any_custom_endpoint(endpoints))
}

/// Maps a Custom Endpoint's wire schema onto the client that can drive it.
/// The OpenAI Responses API has no client in this build.
fn kind_for_schema(schema: CustomEndpointSchema) -> Option<DirectProviderKind> {
    match schema {
        CustomEndpointSchema::OpenaiChatCompletions => Some(DirectProviderKind::OpenAiCompatible),
        CustomEndpointSchema::AnthropicMessages => Some(DirectProviderKind::Anthropic),
        CustomEndpointSchema::OpenaiResponses => None,
    }
}

/// Builds a provider from an endpoint's URL + key and one of its models. The
/// model's `name` is the wire slug; an endpoint missing any of the three is
/// unusable.
fn provider_from_endpoint_model(
    endpoint: &CustomEndpoint,
    model: &CustomEndpointModel,
) -> Option<ResolvedProvider> {
    let kind = kind_for_schema(endpoint.schema)?;
    let base_url = endpoint.url.trim().trim_end_matches('/');
    let api_key = endpoint.api_key.trim();
    let model_id = model.name.trim();
    if base_url.is_empty() || api_key.is_empty() || model_id.is_empty() {
        return None;
    }
    Some(ResolvedProvider {
        kind,
        api_key: api_key.to_owned(),
        base_url: base_url.to_owned(),
        model_id: model_id.to_owned(),
    })
}

fn resolve_custom_endpoint_for_config_key(
    endpoints: &[CustomEndpoint],
    config_key: &str,
) -> Option<ResolvedProvider> {
    endpoints.iter().find_map(|endpoint| {
        endpoint
            .models
            .iter()
            .find(|model| model.config_key == config_key)
            .and_then(|model| provider_from_endpoint_model(endpoint, model))
    })
}

fn resolve_any_custom_endpoint(endpoints: &[CustomEndpoint]) -> Option<ResolvedProvider> {
    endpoints.iter().find_map(|endpoint| {
        endpoint
            .models
            .iter()
            .find(|model| !model.name.trim().is_empty())
            .and_then(|model| provider_from_endpoint_model(endpoint, model))
    })
}

fn instantiate(resolved: ResolvedProvider) -> Option<Arc<dyn LlmBackend>> {
    match resolved.kind {
        DirectProviderKind::OpenAi | DirectProviderKind::OpenAiCompatible => {
            Some(Arc::new(openai::OpenAiBackend::new(resolved)))
        }
        DirectProviderKind::Anthropic => Some(Arc::new(anthropic::AnthropicBackend::new(resolved))),
        DirectProviderKind::Gemini => Some(Arc::new(gemini::GeminiBackend::new(resolved))),
    }
}

/// Read provider config from the `WARP_CN_*` env vars. Intended for dev/QA
/// before the settings UI ships in M3; users with a populated
/// `DirectBackendConfig` always take precedence.
fn resolve_from_env() -> Option<ResolvedProvider> {
    let kind = match std::env::var("WARP_CN_DIRECT_PROVIDER").ok()?.as_str() {
        "openai" => DirectProviderKind::OpenAi,
        "openai-compatible" | "compat" => DirectProviderKind::OpenAiCompatible,
        "anthropic" => DirectProviderKind::Anthropic,
        "gemini" => DirectProviderKind::Gemini,
        _ => return None,
    };
    let api_key = std::env::var("WARP_CN_API_KEY")
        .ok()
        .filter(|s| !s.is_empty())?;
    let base_url = std::env::var("WARP_CN_BASE_URL")
        .ok()
        .filter(|s| !s.is_empty())
        .map(|s| s.trim_end_matches('/').to_string())
        .unwrap_or_else(|| default_base_url(kind).to_string());
    let model_id = std::env::var("WARP_CN_MODEL")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| default_model_id(kind).to_string());
    Some(ResolvedProvider {
        kind,
        api_key,
        base_url,
        model_id,
    })
}

fn default_base_url(kind: DirectProviderKind) -> &'static str {
    match kind {
        DirectProviderKind::OpenAi | DirectProviderKind::OpenAiCompatible => {
            "https://api.openai.com"
        }
        DirectProviderKind::Anthropic => "https://api.anthropic.com",
        DirectProviderKind::Gemini => "https://generativelanguage.googleapis.com",
    }
}

fn default_model_id(kind: DirectProviderKind) -> &'static str {
    match kind {
        DirectProviderKind::OpenAi | DirectProviderKind::OpenAiCompatible => "gpt-4o-mini",
        DirectProviderKind::Anthropic => "claude-sonnet-4-6",
        DirectProviderKind::Gemini => "gemini-2.5-flash",
    }
}

fn resolve(config: &DirectBackendConfig, api_keys: &ApiKeyManager) -> Option<ResolvedProvider> {
    // Auto-derive: whichever provider has a usable key wins. Priority order
    // is Anthropic > OpenAI > Gemini (Claude is the strongest tool-using
    // model in 2026); within each, override key beats `ApiKeyManager` key.
    // OpenAI-compatible is handled implicitly: if the OpenAI Base URL is
    // overridden to a non-default host, the user is pointing at a gateway
    // and we still dispatch through the OpenAI client.
    for kind in [
        DirectProviderKind::Anthropic,
        DirectProviderKind::OpenAi,
        DirectProviderKind::Gemini,
    ] {
        let overrides = config.overrides_for(kind);
        if let Some(api_key) = pick_api_key(kind, overrides, api_keys) {
            return Some(ResolvedProvider {
                kind,
                api_key,
                base_url: pick_base_url(kind, overrides),
                model_id: pick_model_id(kind, overrides),
            });
        }
    }
    None
}

/// Picks the API key. Priority: per-provider override (filled via Direct LLM
/// settings UI) → upstream `ApiKeyManager` (BYOK store, unlocked by our fork
/// patch). Returns `None` only if neither has a non-empty value.
///
/// `OpenAiCompatible` deliberately does NOT fall back to the OpenAI-slot key
/// in `ApiKeyManager`: the same physical key can't realistically be both an
/// OpenAI key and a DeepSeek/Qwen key. Compatible-gateway users must configure
/// the key directly in the override.
fn pick_api_key(
    kind: DirectProviderKind,
    overrides: &ProviderOverrides,
    api_keys: &ApiKeyManager,
) -> Option<String> {
    let trimmed_override = overrides.api_key.trim();
    if !trimmed_override.is_empty() {
        return Some(trimmed_override.to_owned());
    }
    let key_owner = api_keys.keys();
    match kind {
        DirectProviderKind::OpenAi => key_owner.openai.clone().filter(|s| !s.is_empty()),
        DirectProviderKind::Anthropic => key_owner.anthropic.clone().filter(|s| !s.is_empty()),
        DirectProviderKind::Gemini => key_owner.google.clone().filter(|s| !s.is_empty()),
        DirectProviderKind::OpenAiCompatible => None,
    }
}

fn pick_base_url(kind: DirectProviderKind, overrides: &ProviderOverrides) -> String {
    let trimmed = overrides.base_url.trim().trim_end_matches('/').to_owned();
    if !trimmed.is_empty() {
        return trimmed;
    }
    default_base_url(kind).to_string()
}

fn pick_model_id(kind: DirectProviderKind, overrides: &ProviderOverrides) -> String {
    let trimmed = overrides.model_id.trim().to_owned();
    if !trimmed.is_empty() {
        return trimmed;
    }
    default_model_id(kind).to_string()
}

#[cfg(test)]
#[path = "mod_test.rs"]
mod tests;
