//! OpenAI Chat Completions client used by the Direct backend.
//!
//! Targets non-streaming responses for the three "simple LLM" endpoints
//! (dialogue / NL→command / command metadata). Multi-agent streaming and
//! tool-calling get their own client in M4.
//!
//! Same wire format powers OpenAI-compatible gateways (vLLM, LiteLLM,
//! DeepSeek, Qwen, Ollama, OpenRouter, …) — only the `base_url` differs.

use anyhow::{Context, anyhow};
use async_trait::async_trait;
use reqwest::Client;
use serde::{Deserialize, Serialize};

use super::common::{
    COMMANDS_SYSTEM_PROMPT, DIALOGUE_SYSTEM_PROMPT, METADATA_SYSTEM_PROMPT,
    NEXT_COMMAND_MAX_TOKENS, NEXT_COMMAND_SYSTEM_PROMPT, NEXT_COMMAND_TEMPERATURE,
    NextCommandPrompt, api_url, byok_unlimited_request_limit, parse_commands_payload,
    parse_metadata_payload, parse_next_command_payload, truncate_for_log,
};
use super::{LlmBackend, ResolvedProvider};
use crate::ai_assistant::requests::GenerateDialogueResult;
use crate::ai_assistant::utils::TranscriptPart;
use crate::ai_assistant::{AIGeneratedCommand, GenerateCommandsFromNaturalLanguageError};
use crate::server::server_api::generated_command_metadata::{
    GeneratedCommandMetadata, GeneratedCommandMetadataError,
};

pub struct OpenAiBackend {
    provider: ResolvedProvider,
    client: Client,
}

impl OpenAiBackend {
    pub fn new(provider: ResolvedProvider) -> Self {
        Self {
            provider,
            client: Client::new(),
        }
    }

    fn completions_url(&self) -> String {
        api_url(&self.provider.base_url, "v1", "chat/completions")
    }

    async fn chat(
        &self,
        messages: Vec<ChatMessage>,
        options: ChatOptions,
    ) -> anyhow::Result<String> {
        let response_format = options.force_json.then_some(ResponseFormat {
            r#type: "json_object",
        });
        let body = ChatRequest {
            model: &self.provider.model_id,
            messages,
            stream: false,
            response_format,
            max_tokens: options.max_tokens,
            temperature: options.temperature,
            reasoning_effort: options.reasoning_effort,
        };

        let resp = self
            .client
            .post(self.completions_url())
            .bearer_auth(&self.provider.api_key)
            .json(&body)
            .send()
            .await
            .context("OpenAI request transport error")?;

        let status = resp.status();
        let raw = resp.text().await.context("OpenAI response read error")?;

        if !status.is_success() {
            return Err(anyhow!(
                "OpenAI returned HTTP {} (model={}): {}",
                status.as_u16(),
                self.provider.model_id,
                truncate_for_log(&raw, 1024)
            ));
        }

        let parsed: ChatResponse = serde_json::from_str(&raw).with_context(|| {
            format!(
                "OpenAI response parse error: {}",
                truncate_for_log(&raw, 256)
            )
        })?;

        let choice = parsed
            .choices
            .into_iter()
            .next()
            .ok_or_else(|| anyhow!("OpenAI response had no choices"))?;
        let content = choice.message.content.unwrap_or_default();
        if content.trim().is_empty() {
            // Reasoning-style providers spend the whole budget on hidden
            // thinking and leave `content` empty; name the cause.
            return Err(anyhow!(
                "OpenAI response had no content (finish_reason={})",
                choice.finish_reason.as_deref().unwrap_or("unknown")
            ));
        }

        Ok(content)
    }
}

#[cfg_attr(not(target_family = "wasm"), async_trait)]
#[cfg_attr(target_family = "wasm", async_trait(?Send))]
impl LlmBackend for OpenAiBackend {
    async fn generate_dialogue_answer(
        &self,
        transcript: Vec<TranscriptPart>,
        prompt: String,
    ) -> anyhow::Result<GenerateDialogueResult> {
        let mut messages = Vec::with_capacity(transcript.len() * 2 + 2);
        messages.push(ChatMessage {
            role: "system",
            content: DIALOGUE_SYSTEM_PROMPT.to_string(),
        });
        for part in transcript.iter() {
            let user = part.raw_user_prompt().to_string();
            let assistant = part.raw_assistant_answer().to_string();
            if !user.is_empty() {
                messages.push(ChatMessage {
                    role: "user",
                    content: user,
                });
            }
            if !assistant.is_empty() {
                messages.push(ChatMessage {
                    role: "assistant",
                    content: assistant,
                });
            }
        }
        messages.push(ChatMessage {
            role: "user",
            content: prompt,
        });

        let answer = self.chat(messages, ChatOptions::default()).await?;
        Ok(GenerateDialogueResult::Success {
            answer,
            truncated: false,
            request_limit_info: byok_unlimited_request_limit(),
            transcript_summarized: false,
        })
    }

    async fn generate_commands_from_natural_language(
        &self,
        prompt: String,
    ) -> Result<Vec<AIGeneratedCommand>, GenerateCommandsFromNaturalLanguageError> {
        let messages = vec![
            ChatMessage {
                role: "system",
                content: COMMANDS_SYSTEM_PROMPT.to_string(),
            },
            ChatMessage {
                role: "user",
                content: prompt,
            },
        ];

        let raw = self.chat(messages, ChatOptions::JSON).await.map_err(|e| {
            log::error!("DirectBackend OpenAI generate_commands failed: {e:#}");
            GenerateCommandsFromNaturalLanguageError::Other
        })?;

        parse_commands_payload(&raw).map_err(|e| {
            log::error!("DirectBackend OpenAI generate_commands parse failed: {e:#}");
            GenerateCommandsFromNaturalLanguageError::Other
        })
    }

    async fn generate_metadata_for_command(
        &self,
        command: String,
    ) -> Result<GeneratedCommandMetadata, GeneratedCommandMetadataError> {
        let messages = vec![
            ChatMessage {
                role: "system",
                content: METADATA_SYSTEM_PROMPT.to_string(),
            },
            ChatMessage {
                role: "user",
                content: command,
            },
        ];

        let raw = self.chat(messages, ChatOptions::JSON).await.map_err(|e| {
            log::error!("DirectBackend OpenAI generate_metadata failed: {e:#}");
            GeneratedCommandMetadataError::Other
        })?;

        parse_metadata_payload(&raw).map_err(|e| {
            log::error!("DirectBackend OpenAI generate_metadata parse failed: {e:#}");
            GeneratedCommandMetadataError::Other
        })
    }

    async fn predict_next_command(&self, prompt: NextCommandPrompt) -> anyhow::Result<String> {
        let messages = vec![
            ChatMessage {
                role: "system",
                content: NEXT_COMMAND_SYSTEM_PROMPT.to_string(),
            },
            ChatMessage {
                role: "user",
                content: prompt.user_prompt,
            },
        ];

        let raw = self.chat(messages, ChatOptions::PREDICT).await?;
        parse_next_command_payload(&raw)
    }
}

// ── Wire types ────────────────────────────────────────────────────────────

/// Per-request generation knobs. `Default` reproduces the pre-existing payload
/// exactly so the dialogue / commands / metadata endpoints are unaffected.
#[derive(Debug, Clone, Copy, Default)]
struct ChatOptions {
    force_json: bool,
    max_tokens: Option<u32>,
    temperature: Option<f32>,
    reasoning_effort: Option<&'static str>,
}

impl ChatOptions {
    const JSON: Self = Self {
        force_json: true,
        max_tokens: None,
        temperature: None,
        reasoning_effort: None,
    };

    /// Prediction is a latency-bound hotkey: a reasoning model spends the whole
    /// budget on hidden thinking and returns an empty `content`, so thinking is
    /// switched off.
    const PREDICT: Self = Self {
        force_json: false,
        max_tokens: Some(NEXT_COMMAND_MAX_TOKENS),
        temperature: Some(NEXT_COMMAND_TEMPERATURE),
        reasoning_effort: Some("none"),
    };
}

#[derive(Serialize)]
struct ChatRequest<'a> {
    model: &'a str,
    messages: Vec<ChatMessage>,
    stream: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    response_format: Option<ResponseFormat>,
    #[serde(skip_serializing_if = "Option::is_none")]
    max_tokens: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    temperature: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    reasoning_effort: Option<&'a str>,
}

#[derive(Serialize)]
struct ChatMessage {
    role: &'static str,
    content: String,
}

#[derive(Serialize)]
struct ResponseFormat {
    r#type: &'static str,
}

#[derive(Deserialize)]
struct ChatResponse {
    choices: Vec<ChatChoice>,
}

#[derive(Deserialize)]
struct ChatChoice {
    message: ChatChoiceMessage,
    #[serde(default)]
    finish_reason: Option<String>,
}

#[derive(Deserialize)]
struct ChatChoiceMessage {
    content: Option<String>,
}
