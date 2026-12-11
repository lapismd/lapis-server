//! Run and evidence model (SRV-WFL-005).

mod attribution;
mod store;

use serde::{Deserialize, Serialize};

pub use attribution::{
    ChainDecision, MAX_CHAIN_DEPTH, MAX_PAYLOAD_BYTES, OwnWrite, PayloadTooLarge, decide_chain,
};
pub use store::{Clock, MemoryRunStore, RunStore, SystemClock};

pub type RunId = String;

/// Run states from LN-PLUG-158.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunStatus {
    Pending,
    Running,
    CancelRequested,
    Completed,
    Failed,
    Cancelled,
    Skipped,
}

impl RunStatus {
    /// A terminal run never changes again.
    pub fn is_terminal(self) -> bool {
        matches!(
            self,
            Self::Completed | Self::Failed | Self::Cancelled | Self::Skipped
        )
    }
}

/// What started a run, with a bounded payload.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TriggerEvent {
    pub kind: String,
    pub payload: serde_json::Value,
}

impl TriggerEvent {
    pub fn manual() -> Self {
        Self {
            kind: "manual".into(),
            payload: serde_json::Value::Null,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Run {
    pub id: RunId,
    pub workflow: String,
    pub fingerprint: String,
    pub trigger: TriggerEvent,
    pub status: RunStatus,
    pub created_ms: u64,
    pub finished_ms: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stream {
    Stdout,
    Stderr,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StepStatus {
    Running,
    Completed,
    Failed,
    Cancelled,
}

/// One append-only evidence payload.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum EvidenceData {
    Log {
        step: Option<String>,
        stream: Stream,
        text: String,
    },
    Step {
        step: String,
        status: StepStatus,
        output: Option<String>,
    },
    Note {
        text: String,
    },
}

/// An evidence row. `sequence` is monotonic per run and starts at 1.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Evidence {
    pub run: RunId,
    pub sequence: u64,
    pub at_ms: u64,
    pub data: EvidenceData,
}
