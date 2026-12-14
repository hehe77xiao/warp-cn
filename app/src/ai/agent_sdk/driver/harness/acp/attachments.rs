//! Turns the attachments on a follow-up prompt into ACP prompt content.
//!
//! Shared-session viewers attach context in the `AgentAttachment` wire shape; the agent only
//! understands `ContentBlock`s. Plain text is inlined as its own text block. Block references
//! and uploaded files are not forwarded: they lived behind the Warp cloud API, which is
//! unavailable in this build, so they are logged and left out rather than failing the turn.
use std::path::Path;

use session_sharing_protocol::common::AgentAttachment;
use url::Url;

use super::protocol::ContentBlock;
use crate::ai::attachment_utils::{DownloadedAttachment, resolve_agent_attachments};

/// Builds the prompt content for `text` plus `attachments`.
pub(super) struct AttachmentResolver;

impl AttachmentResolver {
    pub(super) fn new() -> Self {
        Self
    }

    /// Builds the prompt content for `text` plus `attachments`. The text and any plain-text
    /// selections always go through; unsupported attachment kinds are logged and left out.
    pub(super) async fn prompt_content(
        &self,
        text: String,
        attachments: Vec<AgentAttachment>,
    ) -> Vec<ContentBlock> {
        let (block_ids, selected_text, file_downloads) = resolve_agent_attachments(attachments);
        if !block_ids.is_empty() {
            log::warn!(
                "Ignoring {} block reference(s) on an ACP follow-up; block contents are not \
                 forwarded to the agent yet",
                block_ids.len()
            );
        }
        if !file_downloads.is_empty() {
            log::warn!(
                "Ignoring {} file attachment(s) on an ACP follow-up; file downloads require the \
                 Warp cloud API, which is unavailable in this build",
                file_downloads.len()
            );
        }
        prompt_content(text, selected_text, &[])
    }
}

/// Orders the prompt as the user's text followed by each attachment, so agents that
/// concatenate text blocks read the instruction before its supporting context.
pub(super) fn prompt_content(
    text: String,
    selected_text: Vec<String>,
    downloaded: &[DownloadedAttachment],
) -> Vec<ContentBlock> {
    let mut blocks = vec![ContentBlock::Text { text }];
    blocks.extend(selected_text.into_iter().map(|content| ContentBlock::Text {
        text: format!("<attached_text>\n{content}\n</attached_text>"),
    }));
    blocks.extend(downloaded.iter().map(|file| ContentBlock::ResourceLink {
        uri: file_uri(Path::new(&file.file_path)),
        name: Some(file.file_name.clone()),
    }));
    blocks
}

/// `Url::from_file_path` only accepts absolute paths; downloads always land under the absolute
/// harness working directory, so the fallback exists for callers handing in something else.
fn file_uri(path: &Path) -> String {
    Url::from_file_path(path)
        .map(String::from)
        .unwrap_or_else(|()| format!("file://{}", path.display()))
}

#[cfg(test)]
#[path = "attachments_tests.rs"]
mod tests;
