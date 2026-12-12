//! SRV-WFL-019 and SRV-WFL-022: a run's own writes do not retrigger it.
use lapis_app_protocol::workflows::WorkflowRunStatus;
use lapis_plugin_services::markdown::read_frontmatter;
use lapis_workflow_core::run::MAX_CHAIN_DEPTH;

use super::Harness;

const SET: &str = "  - id: m\n    uses: set-metadata\n    with: { set: { processed: true } }\n";

#[tokio::test(flavor = "multi_thread")]
async fn a_workflow_that_sets_a_property_on_its_trigger_note_runs_once() {
    let h = Harness::new().await;
    h.ready().await;
    h.write_workflow(
        "w",
        "note: { events: [create, modify], debounce: 500ms }",
        SET,
    );
    h.approve("w");
    h.put("a.md", "# a\n").await;
    h.advance(600).await;
    h.wait_runs("w", 1).await;
    assert_eq!(h.runs("w")[0].status, WorkflowRunStatus::Completed);
    let written = read_frontmatter(&h.disk("a.md")).unwrap();
    assert_eq!(
        written.get("processed"),
        Some(&serde_json::json!(true)),
        "{}",
        h.disk("a.md")
    );
    // The indexer reports the workflow's own write; it must not run again.
    h.reindex("a.md").await;
    h.advance(600).await;
    h.stays_at("w", 1).await;
    // A person's edit afterwards is not an own write.
    let edited = format!("{}\nmore\n", h.disk("a.md"));
    h.put("a.md", &edited).await;
    h.advance(600).await;
    h.wait_runs("w", 2).await;
    h.stays_at("w", 2).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_opted_in_chain_stops_at_the_depth_limit_with_a_reason() {
    let h = Harness::new().await;
    h.ready().await;
    let chain = "  - id: m\n    uses: set-metadata\n    with: { set: { depth: \"${{ event.chain_depth }}\" } }\n";
    h.write_workflow(
        "w",
        "note: { events: [create, modify], include_own_writes: true, debounce: 500ms }",
        chain,
    );
    h.approve("w");
    h.put("a.md", "# a\n").await;
    for _ in 0..16 {
        h.advance(600).await;
        let all = h.runs("w");
        if all
            .iter()
            .any(|run| run.status == WorkflowRunStatus::Skipped)
        {
            break;
        }
        h.until("the run to finish", || {
            h.finished("w").len() == h.runs("w").len()
        })
        .await;
        h.reindex("a.md").await;
    }
    let runs = h.runs("w");
    let last = runs
        .iter()
        .find(|run| run.status == WorkflowRunStatus::Skipped)
        .expect("a skipped run");
    assert!(
        h.evidence(last).contains("chain depth"),
        "{}",
        h.evidence(last)
    );
    let completed = runs
        .iter()
        .filter(|run| run.status == WorkflowRunStatus::Completed)
        .count();
    assert_eq!(
        completed,
        MAX_CHAIN_DEPTH as usize + 1,
        "every depth up to the limit runs once"
    );
    assert_eq!(runs.len(), completed + 1, "and the next one is refused");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_user_edit_during_a_run_is_not_mistaken_for_its_write() {
    let h = Harness::new().await;
    h.ready().await;
    h.write_workflow(
        "w",
        "note: { events: [create, modify], debounce: 500ms }",
        SET,
    );
    h.approve("w");
    h.put("a.md", "# a\n").await;
    h.advance(600).await;
    h.wait_runs("w", 1).await;
    // Content that differs from what the run wrote is a person's change.
    h.put("a.md", "# rewritten\n").await;
    h.advance(600).await;
    h.wait_runs("w", 2).await;
}
