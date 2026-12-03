use serde::Serialize;
use serde_json::json;
use strum_macros::{EnumDiscriminants, EnumIter};
use warp_core::telemetry::{EnablementState, TelemetryEvent, TelemetryEventDesc};

/// Where the item was opened from
#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum OpenedFrom {
    ConversationList,
    DetailsPanel,
}

/// Type of artifact clicked
#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ArtifactType {
    Plan,
    Branch,
    PullRequest,
    File,
}

/// Telemetry events for the agent management view
#[derive(Serialize, Debug, EnumDiscriminants)]
#[strum_discriminants(derive(EnumIter))]
pub enum AgentManagementTelemetryEvent {
    /// User opened a conversation
    ConversationOpened {
        conversation_id: String,
        opened_from: OpenedFrom,
    },
    /// User opened a cloud run
    CloudRunOpened {
        task_id: String,
        opened_from: OpenedFrom,
    },
    /// User clicked an artifact button
    ArtifactClicked { artifact_type: ArtifactType },
    /// User copied a conversation link
    /// User copied a session link
    /// User clicked an artifact in the tombstone view
    TombstoneArtifactClicked { artifact_type: ArtifactType },
    /// User clicked "Continue locally" in the tombstone
    #[cfg(not(target_family = "wasm"))]
    TombstoneContinueLocally,
    /// User clicked "Continue" in the tombstone to start a cloud follow-up.
    TombstoneContinueInCloud { task_id: String },
    /// User clicked "Continue locally" in the details panel
    #[cfg(not(target_family = "wasm"))]
    DetailsPanelContinueLocally,
    /// User invoked the /continue-locally slash command
    #[cfg(not(target_family = "wasm"))]
    SlashCommandContinueLocally,
    /// User clicked "Open in Warp" in the tombstone (wasm)
    #[cfg(target_family = "wasm")]
    TombstoneOpenInWarp,
    /// User cancelled a cloud run
    CloudRunCancelled { task_id: String },
    /// User forked a conversation
    ConversationForked { conversation_id: String },
}

impl TelemetryEvent for AgentManagementTelemetryEvent {
    fn name(&self) -> &'static str {
        AgentManagementTelemetryEventDiscriminants::from(self).name()
    }

    fn payload(&self) -> Option<serde_json::Value> {
        match self {
            AgentManagementTelemetryEvent::ConversationOpened {
                conversation_id,
                opened_from,
            } => Some(json!({
                "conversation_id": conversation_id,
                "opened_from": opened_from,
            })),
            AgentManagementTelemetryEvent::CloudRunOpened {
                task_id,
                opened_from,
            } => Some(json!({
                "task_id": task_id,
                "opened_from": opened_from,
            })),
            AgentManagementTelemetryEvent::ArtifactClicked { artifact_type } => {
                Some(json!({ "artifact_type": artifact_type }))
            }
            AgentManagementTelemetryEvent::TombstoneArtifactClicked { artifact_type } => {
                Some(json!({ "artifact_type": artifact_type }))
            }
            #[cfg(not(target_family = "wasm"))]
            AgentManagementTelemetryEvent::TombstoneContinueLocally => None,
            AgentManagementTelemetryEvent::TombstoneContinueInCloud { task_id } => Some(json!({
                "task_id": task_id,
            })),
            #[cfg(not(target_family = "wasm"))]
            AgentManagementTelemetryEvent::DetailsPanelContinueLocally => None,
            #[cfg(not(target_family = "wasm"))]
            AgentManagementTelemetryEvent::SlashCommandContinueLocally => None,
            #[cfg(target_family = "wasm")]
            AgentManagementTelemetryEvent::TombstoneOpenInWarp => None,
            AgentManagementTelemetryEvent::CloudRunCancelled { task_id } => {
                Some(json!({ "task_id": task_id }))
            }
            AgentManagementTelemetryEvent::ConversationForked { conversation_id } => {
                Some(json!({ "conversation_id": conversation_id }))
            }
        }
    }

    fn description(&self) -> &'static str {
        AgentManagementTelemetryEventDiscriminants::from(self).description()
    }

    fn enablement_state(&self) -> EnablementState {
        AgentManagementTelemetryEventDiscriminants::from(self).enablement_state()
    }

    fn contains_ugc(&self) -> bool {
        false
    }

    fn event_descs() -> impl Iterator<Item = Box<dyn TelemetryEventDesc>> {
        warp_core::telemetry::enum_events::<Self>()
    }
}

impl TelemetryEventDesc for AgentManagementTelemetryEventDiscriminants {
    fn name(&self) -> &'static str {
        match self {
            Self::ConversationOpened => "AgentManagement.ConversationOpened",
            Self::CloudRunOpened => "AgentManagement.CloudRunOpened",
            Self::ArtifactClicked => "AgentManagement.ArtifactClicked",
            Self::TombstoneArtifactClicked => "AgentManagement.TombstoneArtifactClicked",
            #[cfg(not(target_family = "wasm"))]
            Self::TombstoneContinueLocally => "AgentManagement.TombstoneContinueLocally",
            Self::TombstoneContinueInCloud => "AgentManagement.TombstoneContinueInCloud",
            #[cfg(not(target_family = "wasm"))]
            Self::DetailsPanelContinueLocally => "AgentManagement.DetailsPanelContinueLocally",
            #[cfg(not(target_family = "wasm"))]
            Self::SlashCommandContinueLocally => "AgentManagement.SlashCommandContinueLocally",
            #[cfg(target_family = "wasm")]
            Self::TombstoneOpenInWarp => "AgentManagement.TombstoneOpenInWarp",
            Self::CloudRunCancelled => "AgentManagement.CloudRunCancelled",
            Self::ConversationForked => "AgentManagement.ConversationForked",
        }
    }

    fn description(&self) -> &'static str {
        match self {
            Self::ConversationOpened => "User opened a conversation",
            Self::CloudRunOpened => "User opened a cloud run",
            Self::ArtifactClicked => "User clicked an artifact button",
            Self::TombstoneArtifactClicked => "User clicked an artifact in the tombstone view",
            #[cfg(not(target_family = "wasm"))]
            Self::TombstoneContinueLocally => "User clicked Continue locally in the tombstone",
            Self::TombstoneContinueInCloud => {
                "User clicked Continue in the tombstone to start a cloud follow-up"
            }
            #[cfg(not(target_family = "wasm"))]
            Self::DetailsPanelContinueLocally => {
                "User clicked Continue locally in the details panel"
            }
            #[cfg(not(target_family = "wasm"))]
            Self::SlashCommandContinueLocally => {
                "User invoked /continue-locally to fork a cloud conversation locally"
            }
            #[cfg(target_family = "wasm")]
            Self::TombstoneOpenInWarp => "User clicked Open in Warp in the tombstone",
            Self::CloudRunCancelled => "User cancelled a cloud run",
            Self::ConversationForked => "User forked a conversation",
        }
    }

    fn enablement_state(&self) -> EnablementState {
        EnablementState::Always
    }
}

warp_core::register_telemetry_event!(AgentManagementTelemetryEvent);
