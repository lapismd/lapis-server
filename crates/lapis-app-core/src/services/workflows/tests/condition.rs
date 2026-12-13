//! SRV-WFL-043 to SRV-WFL-045: the read-only `evaluate_condition` command.
use std::time::Duration;

use lapis_app_protocol::ErrorCode;
use lapis_app_protocol::workflows::*;
use lapis_workflow_core::expr::Limits;
use serde_json::json;

use super::Harness;
use crate::services::workflows::condition::evaluate;

fn run(h: &Harness, source: &str, scope: Option<WorkflowConditionScope>) -> WorkflowConditionResult {
    match h.call(WorkflowCommand::EvaluateCondition {
        source: source.into(),
        scope_sample: scope,
    }) {
        WorkflowValue::ConditionEvaluated { result } => result,
        other => panic!("{other:?}"),
    }
}

fn sample() -> Option<WorkflowConditionScope> {
    Some(WorkflowConditionScope {
        event: Some(json!({ "count": 3, "path": "a.md" })),
        steps: Some(json!({ "get": { "output": { "snapshot": { "version": "v1" } } } })),
        ..Default::default()
    })
}

#[tokio::test(flavor = "multi_thread")]
async fn a_true_and_a_false_condition_report_their_value() {
    let h = Harness::new().await;
    assert_eq!(
        run(&h, "event.count > 1 && event.path == 'a.md'", sample()),
        WorkflowConditionResult::Ok { value: true }
    );
    assert_eq!(
        run(&h, "event.count > 5", sample()),
        WorkflowConditionResult::Ok { value: false }
    );
    assert_eq!(
        run(&h, "steps.get.output.snapshot.version == 'v1'", sample()),
        WorkflowConditionResult::Ok { value: true }
    );
    // Without a sample every root reads as null.
    assert_eq!(
        run(&h, "event.count == null", None),
        WorkflowConditionResult::Ok { value: true }
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_syntax_error_names_the_byte_offset() {
    let h = Harness::new().await;
    for (source, offset) in [
        ("event.count >", 13),
        ("event.count == )", 15),
        ("event.count ?? 1", 12),
        ("true && foo", 8),
        ("'é' == )", 8),
    ] {
        match run(&h, source, None) {
            WorkflowConditionResult::Error {
                kind: WorkflowConditionErrorKind::Syntax,
                offset: Some(found),
                ..
            } => assert_eq!(found, offset, "{source}"),
            other => panic!("{source}: {other:?}"),
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_non_boolean_result_is_an_evaluation_error_without_an_offset() {
    let h = Harness::new().await;
    match run(&h, "event.count", sample()) {
        WorkflowConditionResult::Error {
            kind: WorkflowConditionErrorKind::Eval,
            offset: None,
            message,
        } => assert!(message.contains("not a boolean"), "{message}"),
        other => panic!("{other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_source_over_4096_bytes_is_refused_as_a_syntax_error() {
    let h = Harness::new().await;
    let source = format!("{}true", "true && ".repeat(600));
    assert!(source.len() > 4096);
    match run(&h, &source, None) {
        WorkflowConditionResult::Error {
            kind: WorkflowConditionErrorKind::Syntax,
            offset: Some(4096),
            ..
        } => {}
        other => panic!("{other:?}"),
    }
    let edge = format!("{}true", "true && ".repeat(511));
    assert!(edge.len() <= 4096);
    assert!(matches!(
        run(&h, &edge, None),
        WorkflowConditionResult::Ok { value: true }
    ));
}

#[test]
fn an_exhausted_step_or_time_budget_is_a_limit_error() {
    let steps = Limits {
        max_steps: 3,
        ..Limits::default()
    };
    match evaluate("true && true && true && true", None, &steps).unwrap() {
        WorkflowConditionResult::Error {
            kind: WorkflowConditionErrorKind::Limit,
            offset: None,
            ..
        } => {}
        other => panic!("{other:?}"),
    }
    let time = Limits {
        max_time: Duration::ZERO,
        ..Limits::default()
    };
    assert!(matches!(
        evaluate("true", None, &time).unwrap(),
        WorkflowConditionResult::Error {
            kind: WorkflowConditionErrorKind::Limit,
            ..
        }
    ));
}

#[test]
fn the_engine_limits_are_the_documented_defaults() {
    let limits = Limits::default();
    assert_eq!(limits.max_steps, 10_000);
    assert_eq!(limits.max_time, Duration::from_millis(50));
    assert_eq!(WORKFLOW_CONDITION_SOURCE_LIMIT, 4096);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_oversized_scope_sample_is_an_invalid_request() {
    let h = Harness::new().await;
    let scope = WorkflowConditionScope {
        event: Some(json!({ "text": "x".repeat(70_000) })),
        ..Default::default()
    };
    let error = h
        .client
        .workflows(WorkflowCommand::EvaluateCondition {
            source: "true".into(),
            scope_sample: Some(scope),
        })
        .unwrap_err();
    assert_eq!(error.code(), ErrorCode::InvalidRequest);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_evaluation_starts_no_run_and_needs_no_approval() {
    let h = Harness::new().await;
    h.write_workflow(
        "w",
        "manual",
        "  - id: a\n    run: echo hi\n",
    );
    let before = h.runs("w").len();
    run(&h, "true", None);
    assert_eq!(h.runs("w").len(), before);
}
