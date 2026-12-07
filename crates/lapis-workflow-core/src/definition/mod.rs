//! Typed workflow definitions (SRV-WFL-002).

mod duration;
mod fingerprint;
mod parse;

use std::collections::BTreeMap;
use std::time::Duration;

use serde::{Deserialize, Deserializer, Serialize};

pub use duration::DurationSpec;
pub use parse::{ParseError, parse_definition};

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
    /// Condition expressions; evaluated by the trigger layer, not this crate yet.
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
        fingerprint::of(&self.actions)
    }
}

/// A trigger kind from LN-PLUG-152, written `manual` or `kind: { … }`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Trigger {
    Manual,
    Schedule(ScheduleTrigger),
    Note(NoteTrigger),
    Query(QueryTrigger),
}

impl<'de> Deserialize<'de> for Trigger {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        use serde::de::Error;
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Raw {
            Name(String),
            Map(BTreeMap<String, serde_yaml::Value>),
        }
        let (kind, value) = match Raw::deserialize(deserializer)? {
            Raw::Name(name) if name == "manual" => return Ok(Self::Manual),
            Raw::Name(name) => return Err(D::Error::custom(format!("unknown trigger `{name}`"))),
            Raw::Map(map) if map.len() == 1 => map.into_iter().next().unwrap_or_default(),
            Raw::Map(_) => return Err(D::Error::custom("a trigger names exactly one kind")),
        };
        let invalid = |e: serde_yaml::Error| D::Error::custom(format!("{kind}: {e}"));
        match kind.as_str() {
            "manual" => Ok(Self::Manual),
            "schedule" => serde_yaml::from_value(value)
                .map(Self::Schedule)
                .map_err(invalid),
            "note" => serde_yaml::from_value(value)
                .map(Self::Note)
                .map_err(invalid),
            "query" => serde_yaml::from_value(value)
                .map(Self::Query)
                .map_err(invalid),
            other => Err(D::Error::custom(format!("unknown trigger `{other}`"))),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScheduleTrigger {
    pub cron: Option<String>,
    pub every: Option<DurationSpec>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NoteEvent {
    Create,
    Modify,
    Delete,
    Rename,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NoteTrigger {
    #[serde(default)]
    pub events: Vec<NoteEvent>,
    #[serde(default)]
    pub paths: Vec<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub frontmatter: BTreeMap<String, serde_yaml::Value>,
    pub debounce: Option<DurationSpec>,
    /// Changes made by the workflow's own run are ignored unless set.
    #[serde(default)]
    pub include_own_writes: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QueryKind {
    Tasks,
    Metadata,
    Bases,
    Search,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QueryMode {
    /// Fire when an item enters the result set (the default edge semantics).
    #[default]
    Transition,
    Nonempty,
    Threshold,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QueryTrigger {
    #[serde(rename = "type")]
    pub kind: QueryKind,
    pub view: Option<String>,
    pub query: Option<String>,
    /// A Bases filter (`and` / `or` / `not` groups of rows or formulas) for
    /// `type: bases`; the host evaluates it and requires Bases to be enabled.
    pub filters: Option<serde_json::Value>,
    #[serde(default)]
    pub mode: QueryMode,
    pub threshold: Option<u64>,
    pub every: Option<DurationSpec>,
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
