//! The read-only `evaluate_condition` workflow command (SRV-WFL-043).
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Longest condition source the command evaluates.
pub const WORKFLOW_CONDITION_SOURCE_LIMIT: u32 = 4096;

/// Largest serialized scope sample a request may carry.
pub const WORKFLOW_CONDITION_SCOPE_LIMIT: u32 = 65_536;

/// Sample values a condition may read; every root omitted reads as null.
#[derive(Clone, Debug, Default, Deserialize, Serialize, JsonSchema, TS)]
#[serde(deny_unknown_fields)]
pub struct WorkflowConditionScope {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional, type = "unknown")]
    pub event: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional, type = "unknown")]
    pub vault: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional, type = "unknown")]
    pub run: Option<serde_json::Value>,
    /// `steps.<id>.output` values, keyed by step id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional, type = "unknown")]
    pub steps: Option<serde_json::Value>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
#[ts(rename_all = "snake_case")]
pub enum WorkflowConditionErrorKind {
    /// The source does not parse, or is longer than the source limit.
    Syntax,
    /// The expression read values of the wrong type, or did not yield a boolean.
    Eval,
    /// The step or time budget ran out.
    Limit,
}

/// The outcome of evaluating one condition.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize, JsonSchema, TS)]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
#[ts(tag = "status", rename_all = "snake_case")]
pub enum WorkflowConditionResult {
    Ok {
        value: bool,
    },
    Error {
        kind: WorkflowConditionErrorKind,
        message: String,
        /// Byte offset into the source for a syntax error; absent otherwise.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        offset: Option<u32>,
    },
}
