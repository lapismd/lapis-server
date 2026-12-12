//! SRV-WFL-026: the criteria preview command.
use lapis_app_protocol::ErrorCode;
use lapis_app_protocol::workflows::*;
use serde_json::json;

use super::Harness;

fn preview(h: &Harness, criteria: WorkflowCriteria, limit: Option<u32>) -> WorkflowCriteriaPreview {
    match h.call(WorkflowCommand::CriteriaPreview { criteria, limit }) {
        WorkflowValue::CriteriaPreview { preview } => preview,
        other => panic!("{other:?}"),
    }
}

async fn seeded() -> Harness {
    let h = Harness::new().await;
    for (path, text) in [
        ("a.md", "---\nstatus: open\n---\n"),
        ("b.md", "---\nstatus: open\n---\n"),
        ("c.md", "---\nstatus: done\n---\n"),
    ] {
        h.put(path, text).await;
    }
    h
}

#[tokio::test(flavor = "multi_thread")]
async fn filters_return_paths_total_and_sample() {
    let h = seeded().await;
    let filters = json!({ "and": [{ "column": "status", "op": "=", "value": "open" }] });
    let result = preview(&h, WorkflowCriteria::Filters { filters }, None);
    let mut paths = result.paths.clone();
    paths.sort();
    assert_eq!(paths, ["a.md", "b.md"]);
    assert_eq!(
        (result.total, result.truncated, result.sample.len()),
        (2, false, 2)
    );
    assert!(result.sample[0].contains_key("path"));
}

#[tokio::test(flavor = "multi_thread")]
async fn sql_honours_the_limit_and_reports_the_full_total() {
    let h = seeded().await;
    let sql = "SELECT path, size FROM notes ORDER BY path".to_string();
    let result = preview(&h, WorkflowCriteria::Sql { sql }, Some(2));
    assert_eq!(result.paths, ["a.md", "b.md"]);
    assert_eq!((result.total, result.truncated), (3, true));
    assert!(result.sample[0].contains_key("size"));
}

#[tokio::test(flavor = "multi_thread")]
async fn invalid_criteria_are_invalid_requests() {
    let h = seeded().await;
    for criteria in [
        WorkflowCriteria::Sql {
            sql: "DELETE FROM notes".into(),
        },
        WorkflowCriteria::Sql {
            sql: "SELECT path FROM files".into(),
        },
        WorkflowCriteria::Sql {
            sql: "SELECT 1 AS x FROM notes".into(),
        },
        WorkflowCriteria::Filters {
            filters: json!({ "and": ["file.name == 1"] }),
        },
        WorkflowCriteria::Filters {
            filters: json!({ "and": [{ "column": "x", "op": "~~", "value": 1 }] }),
        },
    ] {
        let error = h
            .client
            .workflows(WorkflowCommand::CriteriaPreview {
                criteria: criteria.clone(),
                limit: None,
            })
            .unwrap_err();
        assert_eq!(
            error.code(),
            ErrorCode::InvalidRequest,
            "{criteria:?}: {error}"
        );
    }
    let formula = h
        .client
        .workflows(WorkflowCommand::CriteriaPreview {
            criteria: WorkflowCriteria::Filters {
                filters: json!({ "and": ["file.name == 1"] }),
            },
            limit: None,
        })
        .unwrap_err();
    assert!(
        formula.to_string().to_lowercase().contains("formula"),
        "{formula}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_preview_starts_no_run() {
    let h = seeded().await;
    preview(
        &h,
        WorkflowCriteria::Sql {
            sql: "SELECT path FROM notes".into(),
        },
        None,
    );
    assert!(h.runs("anything").is_empty());
}
