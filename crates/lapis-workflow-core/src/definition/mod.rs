//! Typed workflow definitions (SRV-WFL-002).

mod duration;
mod fingerprint;
mod parse;
mod trigger;
mod uses;
mod validate;

use std::collections::BTreeMap;
use std::time::Duration;

use serde::{Deserialize, Serialize};

pub use duration::DurationSpec;
pub use parse::{ParseError, parse_definition, parse_definition_with};
pub use trigger::{
    NoteEvent, NoteMatches, NoteTrigger, QueryKind, QueryMode, QueryTrigger, ScheduleTrigger,
    Trigger,
};
pub use uses::{MAX_DELAY, UsesValidator, UsesValidators};

/// Default time an action may run before it is terminated.
pub const DEFAULT_ACTION_TIMEOUT: Duration = Duration::from_secs(300);

/// One workflow file: triggers, optional conditions and ordered actions.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Definition {
    pub name: String,
    #[serde(default = "default_enabled")]
    pub enabled: bool,
    pub on: Vec<Trigger>,
    /// Condition expressions (SRV-WFL-014); every one must hold for the run to start.
    #[serde(default)]
    pub when: Vec<String>,
    #[serde(default)]
    pub concurrency: Option<Concurrency>,
    pub actions: Vec<Action>,
}

fn default_enabled() -> bool {
    true
}

impl Definition {
    /// Stable digest of the executable text, used for approval (LN-PLUG-160).
    pub fn fingerprint(&self) -> String {
        fingerprint::of(self)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ConcurrencyPolicy {
    #[default]
    Skip,
    Queue,
    CancelPrevious,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Concurrency {
    pub group: Option<String>,
    #[serde(default)]
    pub policy: ConcurrencyPolicy,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Retry {
    pub max: u32,
    pub backoff: Option<DurationSpec>,
}

/// One ordered step. `run` selects the command executor; `uses` names another.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Action {
    pub id: String,
    pub run: Option<String>,
    pub uses: Option<String>,
    /// Inputs for the `uses` executor; string values may hold `${{ }}` templates.
    #[serde(default)]
    pub with: BTreeMap<String, serde_json::Value>,
    pub cwd: Option<String>,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    pub timeout: Option<DurationSpec>,
    pub retry: Option<Retry>,
}

impl Action {
    /// Executor kind that runs this action.
    pub fn kind(&self) -> &str {
        self.uses.as_deref().unwrap_or("command")
    }

    pub fn timeout(&self) -> Duration {
        self.timeout.map_or(DEFAULT_ACTION_TIMEOUT, |t| t.0)
    }
}
