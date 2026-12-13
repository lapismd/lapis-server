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

/// A vault whose application database was never opened.
fn unopened(storage: bool) -> (tempfile::TempDir, crate::services::Client, Vec<tempfile::TempDir>) {
    use crate::embedding::host::NativeEmbeddingHost;
    use crate::services::{DatabaseStorage, Runtime, WorkflowStorage};
    let vault_dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(vault_dir.path().join(".lapis/workflows")).unwrap();
    let (profile, state) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let workflows = WorkflowStorage::new(state.path()).unwrap();
    let runtime = if storage {
        let database = DatabaseStorage::new(profile.path(), NativeEmbeddingHost::default()).unwrap();
        Runtime::with_database(database).with_workflows(workflows)
    } else {
        Runtime::default().with_workflows(workflows)
    };
    let runtime = std::sync::Arc::new(runtime);
    let vault = runtime.admit(uuid::Uuid::new_v4(), vault_dir.path()).unwrap();
    let client = vault.attach().unwrap();
    // Keep the runtime and vault alive through the directories' owner.
    std::mem::forget(runtime);
    std::mem::forget(vault);
    (vault_dir, client, vec![profile, state])
}

#[tokio::test(flavor = "multi_thread")]
async fn a_preview_without_an_open_index_is_a_typed_error() {
    for storage in [false, true] {
        let (_vault, client, _dirs) = unopened(storage);
        let error = client
            .workflows(WorkflowCommand::CriteriaPreview {
                criteria: WorkflowCriteria::Sql {
                    sql: "SELECT path FROM notes".into(),
                },
                limit: None,
            })
            .unwrap_err();
        assert_eq!(error.code(), ErrorCode::IndexRequired, "{storage}: {error}");
        assert!(
            error.to_string().to_lowercase().contains("index"),
            "{error}"
        );
    }
}
