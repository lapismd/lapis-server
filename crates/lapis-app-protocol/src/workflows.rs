//! Workflow commands and values (SRV-WFL-007). Independent of the engine crate.
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

mod condition;
pub use condition::*;

/// Largest evidence page a reply may carry.
pub const WORKFLOW_EVIDENCE_PAGE_LIMIT: u32 = 500;

#[derive(Clone, Debug, Deserialize, Serialize, JsonSchema, TS)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
#[ts(tag = "kind", rename_all = "snake_case")]
pub enum WorkflowCommand {
    /// Workflows found under `.lapis/workflows/`, including files that failed to parse.
    List {},
    /// Run history, newest last; optionally for one workflow.
    Runs {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        workflow: Option<String>,
    },
    /// Starts one manual run of an approved workflow.
    Run {
        workflow: String,
    },
    Cancel {
        run_id: String,
    },
    /// Evidence with a sequence greater than `after`.
    Evidence {
        run_id: String,
        #[ts(type = "number")]
        after: u64,
        limit: u32,
    },
    /// Approves exactly the commands whose fingerprint is given.
    Approve {
        workflow: String,
        fingerprint: String,
    },
    Revoke {
        workflow: String,
    },
    /// Validates note criteria and runs them read-only, returning matching
    /// notes. Starts no run and needs no approval.
    CriteriaPreview {
        criteria: WorkflowCriteria,
        /// Paths and sample rows to return, at most 500; defaults to 20.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        limit: Option<u32>,
    },
    /// Replaces the whole set of plugin-contributed triggers (LN-PLUG-183).
    RegisterPluginTriggers {
        triggers: Vec<PluginTriggerDeclaration>,
    },
    /// The accepted plugin triggers.
    PluginTriggers {},
    /// Replaces the whole set of plugin-contributed actions (SRV-WFL-034).
    RegisterPluginActions {
        actions: Vec<PluginActionDeclaration>,
    },
    /// The accepted plugin actions.
    PluginActions {},
    /// Evaluates one `when` condition read-only against a sample scope under
    /// the engine's limits. Starts no run, needs no approval and has no side
    /// effects.
    EvaluateCondition {
        source: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        scope_sample: Option<WorkflowConditionScope>,
    },
}

/// Largest preview a reply may carry.
pub const WORKFLOW_PREVIEW_LIMIT: u32 = 500;

/// Note criteria as a workflow definition writes them under `matches`.
#[derive(Clone, Debug, Deserialize, Serialize, JsonSchema, TS)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
#[ts(tag = "kind", rename_all = "snake_case")]
pub enum WorkflowCriteria {
    /// A Bases-shaped `and` / `or` / `not` filter group.
    Filters {
        #[ts(type = "unknown")]
        filters: serde_json::Value,
    },
    /// One read-only `SELECT` or `WITH` over `notes`, `note_properties`,
    /// `note_tags` and `note_links` that returns a `path` column.
    Sql { sql: String },
}

/// Notes that satisfy criteria right now.
#[derive(Clone, Debug, Deserialize, Serialize, JsonSchema, TS)]
#[serde(deny_unknown_fields)]
pub struct WorkflowCriteriaPreview {
    /// Matching note paths, at most the requested limit.
    pub paths: Vec<String>,
    /// How many notes match in all, counted up to 100,000.
    pub total: u32,
    /// More notes matched than `paths` holds.
    pub truncated: bool,
    /// Result rows keyed by column name, at most the requested limit.
    #[ts(type = "Array<Record<string, unknown>>")]
    pub sample: Vec<serde_json::Map<String, serde_json::Value>>,
}

#[derive(Clone, Debug, Deserialize, Serialize, JsonSchema, TS)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
#[ts(tag = "kind", rename_all = "snake_case")]
pub enum WorkflowValue {
    Workflows {
        workflows: Vec<WorkflowSummary>,
    },
    Runs {
        runs: Vec<WorkflowRun>,
    },
    Started {
        run_id: String,
    },
    Evidence {
        page: WorkflowEvidencePage,
    },
    CriteriaPreview {
        preview: WorkflowCriteriaPreview,
    },
    PluginTriggers {
        triggers: Vec<PluginTriggerDeclaration>,
    },
    PluginActions {
        actions: Vec<PluginActionDeclaration>,
    },
    ConditionEvaluated {
        result: WorkflowConditionResult,
    },
    Done {},
}

#[derive(Clone, Debug, Deserialize, Serialize, JsonSchema, TS)]
#[serde(deny_unknown_fields)]
pub struct WorkflowSummary {
    /// The definition's name, or the file name when it did not parse.
    pub name: String,
    pub path: String,
    pub enabled: bool,
    /// Digest of the executable text; absent when the file did not parse.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub fingerprint: Option<String>,
    pub approved: bool,
    /// Trigger kinds in declaration order.
    pub triggers: Vec<String>,
    pub actions: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub problem: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
#[ts(rename_all = "snake_case")]
pub enum WorkflowRunStatus {
    Pending,
    Running,
    CancelRequested,
    Completed,
    Failed,
    Cancelled,
    Skipped,
}

#[derive(Clone, Debug, Deserialize, Serialize, JsonSchema, TS)]
#[serde(deny_unknown_fields)]
pub struct WorkflowRun {
    pub id: String,
    pub workflow: String,
    pub status: WorkflowRunStatus,
    /// Trigger kind that started the run.
    pub trigger: String,
    #[ts(type = "number")]
    pub created_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional, type = "number")]
    pub finished_ms: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
#[ts(rename_all = "snake_case")]
pub enum WorkflowStream {
    Stdout,
    Stderr,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
#[ts(rename_all = "snake_case")]
pub enum WorkflowStepStatus {
    Running,
    Completed,
    Failed,
    Cancelled,
}

#[derive(Clone, Debug, Deserialize, Serialize, JsonSchema, TS)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
#[ts(tag = "kind", rename_all = "snake_case")]
pub enum WorkflowEvidenceData {
    Log {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        step: Option<String>,
        stream: WorkflowStream,
        text: String,
    },
    Step {
        step: String,
        status: WorkflowStepStatus,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        output: Option<String>,
    },
    Note {
        text: String,
    },
}

#[derive(Clone, Debug, Deserialize, Serialize, JsonSchema, TS)]
#[serde(deny_unknown_fields)]
pub struct WorkflowEvidence {
    #[ts(type = "number")]
    pub sequence: u64,
    #[ts(type = "number")]
    pub at_ms: u64,
    pub data: WorkflowEvidenceData,
}

#[derive(Clone, Debug, Deserialize, Serialize, JsonSchema, TS)]
#[serde(deny_unknown_fields)]
pub struct WorkflowEvidencePage {
    pub run_id: String,
    pub evidence: Vec<WorkflowEvidence>,
    /// Highest sequence returned, or the request's `after` when none; send it back as `after`.
    #[ts(type = "number")]
    pub next_cursor: u64,
    /// The run is terminal and `next_cursor` has reached its last row.
    pub finished: bool,
}

/// A JSON scalar a rule may compare a field against.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize, JsonSchema, TS)]
#[serde(untagged)]
#[ts(type = "string | number | boolean | null")]
pub enum PluginTriggerScalar {
    Null,
    Bool(bool),
    Number(serde_json::Number),
    String(String),
}

/// Keeps an explicit `null` distinct from an absent filter.
fn present<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<PluginTriggerScalar>, D::Error> {
    PluginTriggerScalar::deserialize(deserializer).map(Some)
}

/// How a trigger compares the last seen and current document (LN-PLUG-178).
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize, JsonSchema, TS)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
#[ts(tag = "kind", rename_all = "kebab-case")]
pub enum PluginTriggerRule {
    ArrayItemAdded {
        path: String,
        key: String,
    },
    ArrayItemRemoved {
        path: String,
        key: String,
    },
    FieldChanged {
        path: String,
        key: String,
        field: String,
        #[serde(
            default,
            deserialize_with = "present",
            skip_serializing_if = "Option::is_none"
        )]
        #[ts(optional)]
        from: Option<PluginTriggerScalar>,
        #[serde(
            default,
            deserialize_with = "present",
            skip_serializing_if = "Option::is_none"
        )]
        #[ts(optional)]
        to: Option<PluginTriggerScalar>,
    },
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize, JsonSchema, TS)]
#[serde(deny_unknown_fields)]
pub struct PluginTriggerSource {
    pub glob: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize, JsonSchema, TS)]
#[serde(rename_all = "lowercase")]
#[ts(rename_all = "lowercase")]
pub enum PluginTriggerFieldType {
    String,
    Number,
    Boolean,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize, JsonSchema, TS)]
#[serde(deny_unknown_fields)]
pub struct PluginTriggerPayloadField {
    /// `$item.<dotted>`, `$doc.<dotted>`, `$file.path` or `$file.name`.
    pub from: String,
    #[serde(rename = "type")]
    #[ts(rename = "type")]
    pub kind: PluginTriggerFieldType,
}

/// One declarative plugin trigger (LN-PLUG-176 to LN-PLUG-179).
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize, JsonSchema, TS)]
#[serde(deny_unknown_fields)]
pub struct PluginTriggerDeclaration {
    pub plugin_id: String,
    pub id: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub description: Option<String>,
    pub source: PluginTriggerSource,
    pub rule: PluginTriggerRule,
    #[ts(type = "Record<string, PluginTriggerPayloadField>")]
    pub payload: std::collections::BTreeMap<String, PluginTriggerPayloadField>,
}

/// The JSON type of one plugin action input.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize, JsonSchema, TS)]
#[serde(rename_all = "lowercase")]
#[ts(rename_all = "lowercase")]
pub enum PluginActionInputType {
    String,
    Number,
    Boolean,
}

/// One named input of a plugin action (SRV-WFL-034).
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize, JsonSchema, TS)]
#[serde(deny_unknown_fields)]
pub struct PluginActionInput {
    #[serde(rename = "type")]
    #[ts(rename = "type")]
    pub kind: PluginActionInputType,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub required: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub description: Option<String>,
}

/// One plugin action: a workflow step bound to a native plugin operation.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize, JsonSchema, TS)]
#[serde(deny_unknown_fields)]
pub struct PluginActionDeclaration {
    pub plugin_id: String,
    /// `namespace.name`; the namespace is the plugin id or that id without `lapis-`.
    pub id: String,
    /// The operation id within the same plugin.
    pub operation: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub description: Option<String>,
    #[ts(type = "Record<string, PluginActionInput>")]
    pub input: std::collections::BTreeMap<String, PluginActionInput>,
}
