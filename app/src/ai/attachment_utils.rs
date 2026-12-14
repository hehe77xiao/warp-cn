//! Shared utilities for file-attachment handling (download directory, and building
//! attachment maps from shared-session prompts).
use std::path::{Path, PathBuf};

use session_sharing_protocol::common::AgentAttachment;

use crate::terminal::model::BlockId;

/// Returns the per-session directory for downloading file attachments,
/// based on the agent's working directory.
#[cfg_attr(target_family = "wasm", allow(dead_code))]
pub(crate) fn attachments_download_dir(working_dir: &Path) -> PathBuf {
    working_dir.join(".warp").join("attachments")
}

/// A downloaded file attachment with its resolved path on disk.
pub(crate) struct DownloadedAttachment {
    /// The sanitized display name.
    pub file_name: String,
    /// The full resolved path on disk where the file was downloaded.
    pub file_path: String,
}

/// Splits a shared-session prompt's `AgentAttachment`s into the shapes callers need to stage a
/// follow-up: block references (for the context model), plain-text selections (also for the
/// context model, joined with `\n` by the caller), and file references (attachment id, display
/// name). File references cannot be downloaded in this build — the cloud API that stored them
/// is unavailable — so callers surface them as unsupported.
pub(crate) fn resolve_agent_attachments(
    attachments: Vec<AgentAttachment>,
) -> (Vec<BlockId>, Vec<String>, Vec<(String, String)>) {
    let mut block_ids = Vec::new();
    let mut selected_text_parts = Vec::new();
    let mut file_downloads = Vec::new();
    for attachment in attachments {
        match attachment {
            AgentAttachment::BlockReference { block_id } => {
                block_ids.push(BlockId::from(block_id.to_string()));
            }
            AgentAttachment::PlainText { content } => {
                selected_text_parts.push(content);
            }
            AgentAttachment::FileReference {
                attachment_id,
                file_name,
            } => {
                file_downloads.push((attachment_id, file_name));
            }
        }
    }
    (block_ids, selected_text_parts, file_downloads)
}
