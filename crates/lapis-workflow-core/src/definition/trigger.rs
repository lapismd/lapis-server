//! Trigger kinds (LN-PLUG-152, SRV-WFL-013).

use std::collections::BTreeMap;

use serde::{Deserialize, Deserializer, Serialize};

use super::DurationSpec;

/// A trigger kind from LN-PLUG-152, written `manual` or `kind: { … }`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Trigger {
    Manual,
    Schedule(ScheduleTrigger),
    Note(NoteTrigger),
    Query(QueryTrigger),
    Plugin(PluginTrigger),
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
            "plugin" => serde_yaml::from_value(value)
                .map(Self::Plugin)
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
    /// IANA zone name the `cron` expression is evaluated in; UTC when absent.
    pub timezone: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NoteEvent {
    Create,
    Modify,
    Delete,
    Rename,
}

/// Exactly one of `filters` or `sql`; the parser enforces it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NoteMatches {
    pub filters: Option<serde_json::Value>,
    pub sql: Option<String>,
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
    /// Content predicate over metadata: Bases-style `filters` or a read-only `sql` query.
    pub matches: Option<NoteMatches>,
    pub debounce: Option<DurationSpec>,
    /// Changes made by the workflow's own run are ignored unless set.
    #[serde(default)]
    pub include_own_writes: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QueryKind {
    Tasks,
    /// Note metadata; `bases` is the legacy spelling of the same type.
    #[serde(alias = "bases")]
    Metadata,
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
    /// A filter group (`and` / `or` / `not`) for `type: metadata`.
    pub filters: Option<serde_json::Value>,
    /// A read-only SQL query for `type: metadata`, used instead of `filters`.
    pub sql: Option<String>,
    #[serde(default)]
    pub mode: QueryMode,
    pub threshold: Option<u64>,
    pub every: Option<DurationSpec>,
}

/// A plugin-contributed trigger, written `plugin: { trigger: "<id>", where: … }`
/// (LN-PLUG-182). The id is checked against the host's registered triggers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PluginTrigger {
    pub trigger: String,
    /// A condition over `event`; the occurrence runs only when it holds.
    #[serde(rename = "where")]
    pub condition: Option<String>,
    /// Changes made by the workflow's own run are ignored unless set.
    #[serde(default)]
    pub include_own_writes: bool,
}
