//! Event payload bounds and own-write attribution (SRV-WFL-019).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::TriggerEvent;

/// Largest serialized trigger payload kept with a run.
pub const MAX_PAYLOAD_BYTES: usize = 64 * 1024;

/// Deepest chain of workflow-triggered-by-workflow runs allowed.
pub const MAX_CHAIN_DEPTH: u32 = 8;

const DEPTH_KEY: &str = "chain_depth";

/// A payload that cannot be stored with a run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PayloadTooLarge {
    pub bytes: usize,
}

impl std::fmt::Display for PayloadTooLarge {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "event payload is {} bytes; the limit is {MAX_PAYLOAD_BYTES}",
            self.bytes
        )
    }
}

impl std::error::Error for PayloadTooLarge {}

impl TriggerEvent {
    /// An event whose payload is bounded to [`MAX_PAYLOAD_BYTES`].
    pub fn with_payload(kind: &str, payload: Value) -> Result<Self, PayloadTooLarge> {
        let bytes = payload.to_string().len();
        if bytes > MAX_PAYLOAD_BYTES {
            return Err(PayloadTooLarge { bytes });
        }
        Ok(Self {
            kind: kind.to_string(),
            payload,
        })
    }

    /// How many workflow-made writes led to this event; zero for a user change.
    pub fn chain_depth(&self) -> u32 {
        self.payload
            .get(DEPTH_KEY)
            .and_then(Value::as_u64)
            .map_or(0, |depth| depth.min(u64::from(u32::MAX)) as u32)
    }

    /// The same event carrying `depth` as its `chain_depth`.
    pub fn with_chain_depth(mut self, depth: u32) -> Self {
        let mut map = match self.payload {
            Value::Object(map) => map,
            _ => Map::new(),
        };
        map.insert(DEPTH_KEY.into(), Value::from(depth));
        self.payload = Value::Object(map);
        self
    }
}

/// Identity a run attaches to every note write it makes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OwnWrite {
    pub run_id: String,
    pub workflow: String,
    /// Chain depth of the event that started the writing run.
    pub chain_depth: u32,
}

impl OwnWrite {
    /// Reads the identity the engine exports to executors.
    pub fn from_env(env: &BTreeMap<String, String>) -> Option<Self> {
        Some(Self {
            run_id: env.get("LAPIS_WORKFLOW_RUN_ID")?.clone(),
            workflow: env.get("LAPIS_WORKFLOW_NAME").cloned().unwrap_or_default(),
            chain_depth: env
                .get("LAPIS_WORKFLOW_CHAIN_DEPTH")
                .and_then(|depth| depth.parse().ok())
                .unwrap_or(0),
        })
    }
}

/// What a dispatcher does with a note event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChainDecision {
    /// Start a run whose event carries this `chain_depth`.
    Run { chain_depth: u32 },
    /// The workflow's own write; ignored unless `include_own_writes`.
    IgnoreOwnWrite,
    /// The chain is too deep; record the reason instead of running.
    DepthLimit { depth: u32, max: u32 },
}

impl ChainDecision {
    /// Evidence text for a decision that does not start a run.
    pub fn reason(&self) -> Option<String> {
        match self {
            Self::Run { .. } => None,
            Self::IgnoreOwnWrite => Some("ignored the workflow's own write".into()),
            Self::DepthLimit { depth, max } => {
                Some(format!("chain depth {depth} exceeds the limit of {max}"))
            }
        }
    }
}

/// Decides how `workflow` treats an event, given who wrote the note change.
pub fn decide_chain(
    own_write: Option<&OwnWrite>,
    workflow: &str,
    include_own_writes: bool,
) -> ChainDecision {
    let Some(write) = own_write else {
        return ChainDecision::Run { chain_depth: 0 };
    };
    if write.workflow == workflow && !include_own_writes {
        return ChainDecision::IgnoreOwnWrite;
    }
    let depth = write.chain_depth.saturating_add(1);
    if depth > MAX_CHAIN_DEPTH {
        return ChainDecision::DepthLimit {
            depth,
            max: MAX_CHAIN_DEPTH,
        };
    }
    ChainDecision::Run { chain_depth: depth }
}
