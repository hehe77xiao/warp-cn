//! Shared helpers across the OpenAI / Anthropic / Gemini backends:
//! the JSON-payload parsers for `generate_commands` / `generate_metadata`,
//! the ```json fence stripper, the next-command prompt assembly, and the BYOK
//! unlimited request-limit stub.

use anyhow::{Context, anyhow};
use chrono::Utc;
use serde_json::Value;
use warp_graphql::scalars::time::ServerTimestamp;

use crate::ai::predict::generate_ai_input_suggestions::GenerateAIInputSuggestionsRequest;
use crate::ai::request_usage_model::{RequestLimitInfo, RequestLimitRefreshDuration};
use crate::ai_assistant::{AIGeneratedCommand, AIGeneratedCommandParameter};
use crate::server::server_api::generated_command_metadata::{
    GeneratedArgument, GeneratedCommandMetadata,
};

/// System prompt that asks the LLM to return a JSON object describing one or
/// more shell commands that satisfy the natural-language input.
pub const COMMANDS_SYSTEM_PROMPT: &str = r#"You are a shell command suggester for the Warp terminal.
Given a natural language description, return a JSON object with a single key
`commands` whose value is an array of suggestions. Each suggestion has:
  - `command` (string): the full shell command, with `{{argument}}` placeholders
    where the user should fill in values
  - `description` (string): a short, friendly explanation
  - `parameters` (array): one entry per `{{argument}}`, each shaped like
      { "id": "<argument_name>", "description": "<what to put here>" }

Return ONLY valid JSON; no Markdown, no commentary, no preamble."#;

/// System prompt that asks the LLM to return metadata for a single command.
pub const METADATA_SYSTEM_PROMPT: &str = r#"You analyse a single shell command for the Warp terminal.
Return ONLY a JSON object with these keys:
  - `command` (string): the command with `{{name}}` placeholders for each argument
  - `title`   (string): a short, human-friendly name (≤ 60 chars)
  - `description` (string): one sentence explaining what the command does
  - `arguments` (array): each entry is
      { "name": "<placeholder name>", "description": "<purpose>", "default_value": "<example or empty>" }

If the command has no arguments, return `arguments: []`. No Markdown, no commentary."#;

/// System prompt for the AI Chat side panel / # natural-language conversations.
pub const DIALOGUE_SYSTEM_PROMPT: &str = "You are Warp's terminal assistant. Answer the user's question concisely. \
     Use Markdown formatting for code blocks; keep responses focused on the terminal context.";

/// System prompt for one-shot next-command prediction. The upstream Warp-cloud
/// prompt is not visible to this client, so this is authored locally; keep it
/// terse and hard-constrained so a weak model can't drift into prose.
pub const NEXT_COMMAND_SYSTEM_PROMPT: &str = r#"You predict the single next shell command a user will run in a terminal.

Reply with exactly one shell command and nothing else:
- No prose, no explanation, no question, no commentary.
- No Markdown fences, no quotes around the command, no JSON, no bullet.
- One line only.
- If a current input prefix is given, the command MUST begin with that prefix verbatim.
- Use the working directory, the last exit code and the recent output to choose.
- Prefer a command the user can run safely right now; never invent secrets or credentials."#;

/// Prediction returns one short command, but reasoning-style providers spend
/// most of the budget on hidden thinking before they emit it; 128 leaves the
/// answer empty.
pub const NEXT_COMMAND_MAX_TOKENS: u32 = 512;

/// Deterministic output: the same context must not produce a different command.
pub const NEXT_COMMAND_TEMPERATURE: f32 = 0.;

/// Char budgets for the prompt sections. A miss by the credential filter has a
/// bounded blast radius because of these caps.
const MAX_HISTORY_CONTEXT_CHARS: usize = 4000;
const MAX_HISTORY_CONTEXT_LINES: usize = 24;
const MAX_DIRECTORY_HISTORY_COMMANDS: usize = 15;
const MAX_HISTORY_COMMAND_CHARS: usize = 200;
const MAX_CONTEXT_MESSAGE_CHARS: usize = 600;
const MAX_SYSTEM_CONTEXT_CHARS: usize = 800;
const MAX_BLOCK_CONTEXT_CHARS: usize = 900;

/// Longest accepted prediction. Longer output is prose, not a command.
const MAX_PREDICTED_COMMAND_CHARS: usize = 400;

/// The context carrier for `LlmBackend::predict_next_command`: everything a
/// provider needs is already flattened into one user message, so the providers
/// differ only in wire format.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NextCommandPrompt {
    pub user_prompt: String,
}

/// Assembles the local prediction prompt from the same request struct the
/// Warp-cloud path uses, plus the commands recently run in the current
/// directory. Nothing here is sent to any Warp endpoint.
pub fn build_next_command_prompt(
    request: &GenerateAIInputSuggestionsRequest,
    directory_history: &[String],
) -> NextCommandPrompt {
    let mut prompt = String::new();

    if let Some(system_context) = request.system_context.as_deref() {
        let system_context = system_context.trim();
        if !system_context.is_empty() {
            prompt.push_str("## Environment\n");
            prompt.push_str(&truncate_chars(system_context, MAX_SYSTEM_CONTEXT_CHARS));
            prompt.push('\n');
        }
    }

    if !directory_history.is_empty() {
        prompt.push_str("\n## Recent commands in the current directory (newest first)\n");
        for command in directory_history
            .iter()
            .take(MAX_DIRECTORY_HISTORY_COMMANDS)
        {
            prompt.push_str(&truncate_chars(command, MAX_HISTORY_COMMAND_CHARS));
            prompt.push('\n');
        }
    }

    if !request.history_context.is_empty() {
        prompt.push_str("\n## Command history (JSON lines, oldest to newest)\n");
        let history = last_lines(&request.history_context, MAX_HISTORY_CONTEXT_LINES);
        prompt.push_str(&truncate_chars(&history, MAX_HISTORY_CONTEXT_CHARS));
        prompt.push('\n');
    }

    if !request.context_messages.is_empty() {
        prompt.push_str("\n## Recent blocks in this session (JSON: input, output, context)\n");
        for message in request.context_messages.iter().rev().take(5).rev() {
            prompt.push_str(&truncate_chars(message, MAX_CONTEXT_MESSAGE_CHARS));
            prompt.push('\n');
        }
    }

    if let Some(block_context) = request.block_context.as_ref() {
        if let Ok(serialized) = serde_json::to_string(&**block_context) {
            prompt.push_str("\n## Last completed block (JSON)\n");
            prompt.push_str(&truncate_chars(&serialized, MAX_BLOCK_CONTEXT_CHARS));
            prompt.push('\n');
        }
    }

    prompt.push_str("\n## Current input prefix\n");
    match request.prefix.as_deref() {
        Some(prefix) if !prefix.is_empty() => {
            prompt.push_str(prefix);
            prompt.push_str("\nThe command MUST start with this prefix.");
        }
        _ => prompt.push_str("(empty) Predict the full next command."),
    }

    NextCommandPrompt {
        user_prompt: prompt,
    }
}

/// Turns a model response into a single command, rejecting anything that is not
/// a command (empty, JSON, prose, over-long).
pub fn parse_next_command_payload(raw: &str) -> anyhow::Result<String> {
    // Fence lines are dropped rather than prefix-stripped: providers tag them
    // with a language (`sh`, `bash`, …) as often as they use bare fences.
    let command = raw
        .lines()
        .map(str::trim)
        .filter(|line| !line.starts_with("```"))
        .map(|line| line.trim_matches('`').trim())
        .find(|line| !line.is_empty())
        .unwrap_or_default();

    if command.is_empty() {
        return Err(anyhow!("prediction response was empty"));
    }
    // The upstream JSON-shape guard, applied here to the raw model text.
    if command.starts_with('{') || command.starts_with('[') {
        return Err(anyhow!(
            "prediction response is not a command: {}",
            truncate_for_log(command, 128)
        ));
    }
    if command.chars().count() > MAX_PREDICTED_COMMAND_CHARS {
        return Err(anyhow!(
            "prediction response is too long to be a command: {}",
            truncate_for_log(command, 128)
        ));
    }
    Ok(command.to_owned())
}

/// Keeps the newest `max` lines, dropping the oldest.
fn last_lines(s: &str, max: usize) -> String {
    let lines: Vec<&str> = s.lines().collect();
    if lines.len() <= max {
        return s.to_owned();
    }
    lines[lines.len() - max..].join("\n")
}

/// Truncates at a character boundary so CJK payloads don't split mid-codepoint.
fn truncate_chars(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_owned();
    }
    let cut = s.char_indices().nth(max).map(|(i, _)| i).unwrap_or(s.len());
    format!("{}…(truncated)", &s[..cut])
}

pub fn parse_commands_payload(raw: &str) -> anyhow::Result<Vec<AIGeneratedCommand>> {
    let value: Value = serde_json::from_str(strip_json_fence(raw))
        .with_context(|| format!("not valid JSON: {}", truncate_for_log(raw, 256)))?;
    let array = value
        .get("commands")
        .and_then(|v| v.as_array())
        .ok_or_else(|| anyhow!("missing `commands` array in response"))?;

    let mut out = Vec::with_capacity(array.len());
    for entry in array {
        let command = entry
            .get("command")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string();
        if command.is_empty() {
            continue;
        }
        let description = entry
            .get("description")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string();
        let parameters = entry
            .get("parameters")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|p| {
                        let id = p.get("id").and_then(|v| v.as_str()).unwrap_or_default();
                        if id.is_empty() {
                            return None;
                        }
                        let desc = p
                            .get("description")
                            .and_then(|v| v.as_str())
                            .unwrap_or_default();
                        Some(AIGeneratedCommandParameter::new(
                            id.to_string(),
                            desc.to_string(),
                        ))
                    })
                    .collect()
            })
            .unwrap_or_default();

        out.push(AIGeneratedCommand::new(command, description, parameters));
    }
    Ok(out)
}

pub fn parse_metadata_payload(raw: &str) -> anyhow::Result<GeneratedCommandMetadata> {
    let value: Value = serde_json::from_str(strip_json_fence(raw))
        .with_context(|| format!("not valid JSON: {}", truncate_for_log(raw, 256)))?;

    let command = value
        .get("command")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow!("missing `command`"))?
        .to_string();
    let title = value
        .get("title")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let description = value
        .get("description")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let arguments = value
        .get("arguments")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|a| {
                    let name = a.get("name").and_then(|v| v.as_str()).unwrap_or_default();
                    if name.is_empty() {
                        return None;
                    }
                    let desc = a
                        .get("description")
                        .and_then(|v| v.as_str())
                        .unwrap_or_default()
                        .to_string();
                    let default_value = a
                        .get("default_value")
                        .and_then(|v| v.as_str())
                        .unwrap_or_default()
                        .to_string();
                    Some(GeneratedArgument {
                        name: name.to_string(),
                        description: desc,
                        default_value,
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    Ok(GeneratedCommandMetadata {
        command,
        title,
        description,
        arguments,
    })
}

/// Some providers (Ollama, older Anthropic-compat gateways) wrap JSON output in
/// ```json fences even when asked not to. Strip them before parsing.
pub fn strip_json_fence(raw: &str) -> &str {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed.strip_prefix("```json") {
        return rest.trim_end_matches("```").trim();
    }
    if let Some(rest) = trimmed.strip_prefix("```") {
        return rest.trim_end_matches("```").trim();
    }
    trimmed
}

pub fn truncate_for_log(s: &str, max: usize) -> String {
    if s.len() <= max {
        s.to_string()
    } else {
        // Byte budgets land mid-codepoint on CJK payloads, so cut at the last
        // character that still fits.
        let cut = s
            .char_indices()
            .take_while(|(i, _)| *i < max)
            .map(|(i, _)| i)
            .last()
            .unwrap_or(0);
        format!("{}…(truncated)", &s[..cut])
    }
}

/// Builds the request URL for `path` under `base_url`.
///
/// Gateways disagree on whether the API version belongs to the base URL:
/// OpenAI serves `https://api.openai.com/v1/chat/completions`, while Volcano
/// Ark serves the same Chat Completions API at
/// `https://ark.cn-beijing.volces.com/api/v3/chat/completions` — no `/v1`
/// segment at all. Appending `/{version}/{path}` unconditionally 404s on the
/// latter, so the version segment is only inserted when the base URL does not
/// already end in one (`v1`, `v2`, `v3`, `v1beta`, …) and does not already
/// carry the full path.
pub fn api_url(base_url: &str, version: &str, path: &str) -> String {
    let base = base_url.trim().trim_end_matches('/');
    if base.ends_with(path) {
        return base.to_owned();
    }
    if ends_with_version_segment(base) {
        format!("{base}/{path}")
    } else {
        format!("{base}/{version}/{path}")
    }
}

/// Whether the URL's last path segment is an API version tag. Hosts never
/// qualify: `api.openai.com` and `ark.cn-beijing.volces.com` fail the digit
/// check that `v3` and `v1beta` pass.
fn ends_with_version_segment(url: &str) -> bool {
    let Some(last) = url.rsplit('/').next() else {
        return false;
    };
    let Some(version) = last.strip_prefix('v') else {
        return false;
    };
    let digit_len = version
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(version.len());
    digit_len > 0
        && version[digit_len..]
            .chars()
            .all(|c| c.is_ascii_alphabetic())
}

/// Direct mode bypasses Warp Credits entirely; we still have to populate the
/// `RequestLimitInfo` field on `GenerateDialogueResult::Success` so downstream
/// rate-limit UI doesn't surface "you're out of credits".
pub fn byok_unlimited_request_limit() -> RequestLimitInfo {
    let next_refresh_time = ServerTimestamp::new(Utc::now() + chrono::Duration::days(365));
    RequestLimitInfo {
        limit: usize::MAX,
        num_requests_used_since_refresh: 0,
        included_usage_cents: None,
        usage_cents_used_since_last_refresh: None,
        next_refresh_time,
        is_unlimited: true,
        request_limit_refresh_duration: RequestLimitRefreshDuration::Monthly,
        is_unlimited_voice: true,
        voice_request_limit: usize::MAX,
        voice_requests_used_since_last_refresh: 0,
        is_unlimited_codebase_indices: true,
        max_codebase_indices: usize::MAX,
        max_files_per_repo: usize::MAX,
        embedding_generation_batch_size: 100,
    }
}

#[cfg(test)]
#[path = "common_tests.rs"]
mod tests;
