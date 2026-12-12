//! SRV-WFL-025: query triggers fire on edges and keep their state across restarts.
use lapis_app_protocol::workflows::WorkflowRunStatus;

use super::Harness;

const OPEN: &str = "---\nstatus: open\n---\n";
const DONE: &str = "---\nstatus: done\n---\n";
const FILTERS: &str = "filters: { and: [{ column: status, op: \"=\", value: open }] }, every: 1m";

fn query(extra: &str) -> String {
    format!("query: {{ type: metadata, {FILTERS}{extra} }}")
}

#[tokio::test(flavor = "multi_thread")]
async fn an_item_fires_when_it_enters_and_again_only_after_leaving() {
    let h = Harness::new().await;
    h.ready().await;
    h.put("a.md", OPEN).await;
    h.logging("q", &query(""), "${{ event.path }}");
    h.advance_scheduled(0).await;
    // The first evaluation records what is already there.
    h.stays_at("q", 0).await;
    h.put("c.md", OPEN).await;
    h.wait_runs("q", 1).await;
    assert_eq!(h.log(), ["c.md"]);
    // Still true: no second fire, however often it is evaluated.
    h.advance_scheduled(61_000).await;
    h.advance_scheduled(61_000).await;
    h.stays_at("q", 1).await;
    h.put("c.md", DONE).await;
    h.advance_scheduled(61_000).await;
    h.put("c.md", OPEN).await;
    h.wait_runs("q", 2).await;
    assert_eq!(h.log(), ["c.md", "c.md"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn edge_state_survives_a_restart() {
    let mut h = Harness::new().await;
    h.ready().await;
    h.put("a.md", OPEN).await;
    h.logging("q", &query(""), "${{ event.path }}");
    h.advance_scheduled(0).await;
    h.put("b.md", OPEN).await;
    h.until("the first fire", || h.log().len() == 1).await;
    h.restart().await;
    h.advance_scheduled(61_000).await;
    h.stays_at("q", 0).await;
    assert_eq!(
        h.log(),
        ["b.md"],
        "a restart replays nothing that already fired"
    );
    h.put("d.md", OPEN).await;
    h.until("the new item's fire", || h.log().len() == 2).await;
    assert_eq!(h.log(), ["b.md", "d.md"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn nonempty_fires_when_the_result_becomes_non_empty() {
    let h = Harness::new().await;
    h.ready().await;
    h.logging("q", &query(", mode: nonempty"), "${{ event.count }}");
    h.advance_scheduled(0).await;
    h.stays_at("q", 0).await;
    h.put("a.md", OPEN).await;
    h.until("the rising edge", || h.log().len() == 1).await;
    h.put("b.md", OPEN).await;
    h.advance_scheduled(61_000).await;
    h.stays_at("q", 1).await;
    h.put("a.md", DONE).await;
    h.put("b.md", DONE).await;
    h.advance_scheduled(61_000).await;
    h.put("c.md", OPEN).await;
    h.until("the second rising edge", || h.log().len() == 2)
        .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn threshold_fires_when_the_count_reaches_it() {
    let h = Harness::new().await;
    h.ready().await;
    h.logging(
        "q",
        &query(", mode: threshold, threshold: 2"),
        "${{ event.count }}",
    );
    h.put("a.md", OPEN).await;
    h.advance_scheduled(0).await;
    h.stays_at("q", 0).await;
    h.put("b.md", OPEN).await;
    h.until("the threshold edge", || h.log().len() == 1).await;
    assert_eq!(h.log(), ["2"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_failing_query_records_one_skipped_run_and_starts_no_action() {
    let h = Harness::new().await;
    h.ready().await;
    h.logging(
        "q",
        "query: { type: metadata, sql: \"SELECT path FROM files\", every: 1m }",
        "x",
    );
    h.advance_scheduled(0).await;
    h.wait_runs("q", 1).await;
    h.advance_scheduled(61_000).await;
    h.advance_scheduled(61_000).await;
    h.stays_at("q", 1).await;
    let run = &h.runs("q")[0];
    assert_eq!(run.status, WorkflowRunStatus::Skipped);
    assert!(
        h.evidence(run).contains("query trigger failed"),
        "{}",
        h.evidence(run)
    );
    assert!(h.log().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn unsupported_query_types_are_recorded_not_silent() {
    let h = Harness::new().await;
    h.ready().await;
    h.logging(
        "q",
        "query: { type: search, query: \"todo\", every: 1m }",
        "x",
    );
    h.advance_scheduled(0).await;
    h.wait_runs("q", 1).await;
    let run = &h.runs("q")[0];
    assert!(
        h.evidence(run).contains("not available"),
        "{}",
        h.evidence(run)
    );
}
