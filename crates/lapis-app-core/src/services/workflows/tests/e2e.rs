//! SRV-WFL-023 and SRV-WFL-027: a note-created workflow with `matches`
//! criteria runs its action end to end.
use lapis_app_protocol::workflows::WorkflowRunStatus;
use lapis_plugin_services::markdown::read_frontmatter;

use super::Harness;

const SET: &str = "  - id: m\n    uses: set-metadata\n    with: { set: { triaged: true } }\n";
const URGENT: &str = "---\ntags: [work]\npriority: 5\n---\n# urgent\n";

fn filters(trigger: &str) -> String {
    format!("note: {{ events: [create], debounce: 500ms, {trigger} }}")
}

#[tokio::test(flavor = "multi_thread")]
async fn a_created_note_that_matches_filters_runs_its_set_metadata_action() {
    let h = Harness::new().await;
    h.ready().await;
    let matches = "matches: { filters: { and: [{ column: priority, op: \">=\", value: 3 }, { column: file.tags, op: hasTag, value: work }] } }";
    h.write_workflow("triage", &filters(matches), SET);
    h.approve("triage");
    h.put("low.md", "---\ntags: [work]\npriority: 1\n---\n# low\n")
        .await;
    h.put("urgent.md", URGENT).await;
    h.advance(600).await;
    h.wait_runs("triage", 1).await;
    h.stays_at("triage", 1).await;
    assert_eq!(h.runs("triage")[0].status, WorkflowRunStatus::Completed);
    let urgent = read_frontmatter(&h.disk("urgent.md")).unwrap();
    assert_eq!(
        urgent.get("triaged"),
        Some(&serde_json::json!(true)),
        "{}",
        h.disk("urgent.md")
    );
    assert!(!h.disk("low.md").contains("triaged"));
}

#[tokio::test(flavor = "multi_thread")]
async fn sql_criteria_see_the_event_note_through_the_path_parameter() {
    let h = Harness::new().await;
    h.ready().await;
    let matches = "matches: { sql: \"SELECT path FROM notes WHERE folder = 'Inbox'\" }";
    h.logging("w", &filters(matches), "${{ event.path }}");
    h.put("Inbox/a.md", "x\n").await;
    h.put("Elsewhere/b.md", "x\n").await;
    h.advance(600).await;
    h.wait_runs("w", 1).await;
    h.stays_at("w", 1).await;
    assert_eq!(h.log(), ["Inbox/a.md"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn tag_and_frontmatter_filters_apply_before_any_criteria() {
    let h = Harness::new().await;
    h.ready().await;
    h.logging(
        "w",
        "note: { events: [create], tags: [work], frontmatter: { status: open }, debounce: 500ms }",
        "${{ event.path }}",
    );
    h.put("a.md", "---\ntags: [work/notes]\nstatus: open\n---\n")
        .await;
    h.put("b.md", "---\ntags: [work]\nstatus: closed\n---\n")
        .await;
    h.put("c.md", "---\nstatus: open\n---\n").await;
    h.advance(600).await;
    h.wait_runs("w", 1).await;
    h.stays_at("w", 1).await;
    assert_eq!(h.log(), ["a.md"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_delete_is_judged_by_the_last_indexed_snapshot() {
    let mut h = Harness::new().await;
    h.put("keep.md", "---\npriority: 1\n---\n").await;
    h.put("drop.md", "---\npriority: 9\n---\n").await;
    h.logging(
        "w",
        "note: { events: [delete], debounce: 500ms, matches: { filters: { and: [{ column: priority, op: \">\", value: 5 }] } } }",
        "${{ event.event }} ${{ event.path }}",
    );
    h.restart().await;
    h.remove("keep.md").await;
    h.remove("drop.md").await;
    h.advance(600).await;
    h.wait_runs("w", 1).await;
    h.stays_at("w", 1).await;
    assert_eq!(h.log(), ["delete drop.md"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn invalid_criteria_record_a_skipped_run_instead_of_starting_actions() {
    let h = Harness::new().await;
    h.ready().await;
    h.logging(
        "w",
        &filters("matches: { sql: \"SELECT path FROM files\" }"),
        "x",
    );
    h.put("a.md", "x\n").await;
    h.advance(600).await;
    h.wait_runs("w", 1).await;
    let run = &h.runs("w")[0];
    assert_eq!(run.status, WorkflowRunStatus::Skipped);
    assert!(
        h.evidence(run).contains("note criteria failed"),
        "{}",
        h.evidence(run)
    );
    assert!(h.log().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn an_unapproved_workflow_gets_no_trigger_runs() {
    let h = Harness::new().await;
    h.ready().await;
    h.write_workflow(
        "w",
        "note: { debounce: 500ms }",
        "  - id: a\n    run: \"echo x >> events.log\"\n",
    );
    h.put("a.md", "x\n").await;
    h.advance(600).await;
    h.stays_at("w", 0).await;
    assert!(h.log().is_empty());
}
