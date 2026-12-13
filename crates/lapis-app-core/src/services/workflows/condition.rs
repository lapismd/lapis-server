//! The `evaluate_condition` command (SRV-WFL-043 to SRV-WFL-045): one `when`
//! condition against a sample scope, read-only and under the engine's limits.
use lapis_app_protocol::ErrorCode;
use lapis_app_protocol::workflows::{
    WORKFLOW_CONDITION_SCOPE_LIMIT, WorkflowConditionErrorKind, WorkflowConditionResult,
    WorkflowConditionScope,
};
use lapis_workflow_core::expr::{ErrorKind, Limits, Scope, evaluate_condition};
use serde_json::Value;

use crate::services::{Error, Result};

/// Stack for one evaluation, ample for the deepest chain 4096 bytes can spell.
const EVALUATION_STACK: usize = 8 * 1024 * 1024;

fn scope(sample: Option<WorkflowConditionScope>) -> Result<Scope> {
    let sample = sample.unwrap_or_default();
    let size = serde_json::to_vec(&sample).map_or(usize::MAX, |bytes| bytes.len());
    if size > WORKFLOW_CONDITION_SCOPE_LIMIT as usize {
        return Err(Error::new(
            ErrorCode::InvalidRequest,
            "The scope sample is larger than 64 KiB",
        ));
    }
    let root = |value: Option<Value>| value.unwrap_or(Value::Null);
    Ok(Scope {
        event: root(sample.event),
        vault: root(sample.vault),
        run: root(sample.run),
        steps: root(sample.steps),
    })
}

/// Evaluates `source` with the engine's limits unless a test supplies its own.
pub(super) fn evaluate(
    source: &str,
    sample: Option<WorkflowConditionScope>,
    limits: &Limits,
) -> Result<WorkflowConditionResult> {
    let scope = scope(sample)?;
    // A source near the size limit can chain thousands of operators, and the
    // evaluator recurses once per link, so it runs on a stack of its own
    // rather than whatever the calling thread has left.
    let outcome = std::thread::scope(|threads| {
        std::thread::Builder::new()
            .name("workflow-condition".into())
            .stack_size(EVALUATION_STACK)
            .spawn_scoped(threads, || evaluate_condition(source, &scope, limits))
            .map_err(|_| Error::busy())?
            .join()
            .map_err(|_| Error::new(ErrorCode::Io, "The condition could not be evaluated"))
    })?;
    Ok(match outcome {
        Ok(value) => WorkflowConditionResult::Ok { value },
        Err(error) => WorkflowConditionResult::Error {
            kind: match error.kind {
                ErrorKind::Syntax => WorkflowConditionErrorKind::Syntax,
                ErrorKind::Eval => WorkflowConditionErrorKind::Eval,
                ErrorKind::Limit => WorkflowConditionErrorKind::Limit,
            },
            message: error.message,
            offset: error
                .offset
                .map(|offset| u32::try_from(offset).unwrap_or(u32::MAX)),
        },
    })
}
