//! SRV-WFL-032 and SRV-WFL-033: a command step that writes the sidecar its
//! own workflow watches does not loop.
use lapis_app_protocol::workflows::WorkflowRunStatus;
use lapis_workflow_core::run::MAX_CHAIN_DEPTH;

use super::Harness;
use super::plugin_triggers::{comments, doc};

const SIDECAR: &str = ".lapis/comments/c.json";

/// Replaces the sidecar with one reply item, `r-<id>`, as a plugin would append.
fn reply(delay: &str) -> String {
    format!(
        "  - id: reply\n    run: |\n      id=${{{{ event.payload.commentId }}}}\n      {delay}\n      printf '{{\"notePath\":\"a.md\",\"comments\":[{{\"id\":\"r-%s\",\"text\":\"x\",\"resolved\":false}}]}}' \"$id\" > {SIDECAR}\n"
    )
}

async fn looping(h: &Harness, trigger: &str, delay: &str) {
    h.sidecar(SIDECAR, &doc(&[("c-0", "seed")]));
    h.register(vec![comments("lapis-comments", "comments.added")]);
    h.write_workflow("w", &format!("plugin: {trigger}"), &reply(delay));
    h.approve("w");
    h.ready().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_command_that_writes_its_own_sidecar_runs_once() {
    let h = Harness::new().await;
    looping(&h, "{ trigger: comments.added }", "true").await;
    h.sidecar(SIDECAR, &doc(&[("c-1", "hi")]));
    h.wait_runs("w", 1).await;
    h.stays_at("w", 1).await;
    assert_eq!(h.runs("w")[0].status, WorkflowRunStatus::Completed);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_opted_in_command_chain_stops_at_the_depth_limit_with_a_reason() {
    let h = Harness::new().await;
    looping(
        &h,
        "{ trigger: comments.added, include_own_writes: true }",
        "true",
    )
    .await;
    h.sidecar(SIDECAR, &doc(&[("c-1", "hi")]));
    let runs = MAX_CHAIN_DEPTH as usize + 2;
    h.wait_runs("w", runs).await;
    h.stays_at("w", runs).await;
    let all = h.runs("w");
    let skipped: Vec<_> = all
        .iter()
        .filter(|run| run.status == WorkflowRunStatus::Skipped)
        .collect();
    assert_eq!(skipped.len(), 1, "{all:#?}");
    assert!(h.evidence(skipped[0]).contains("chain depth"));
}

#[tokio::test(flavor = "multi_thread")]
async fn an_external_write_after_the_run_settled_still_runs() {
    let h = Harness::new().await;
    looping(&h, "{ trigger: comments.added }", "true").await;
    h.sidecar(SIDECAR, &doc(&[("c-1", "hi")]));
    h.wait_runs("w", 1).await;
    h.stays_at("w", 1).await;
    h.sidecar(SIDECAR, &doc(&[("c-2", "later")]));
    h.wait_runs("w", 2).await;
    h.stays_at("w", 2).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_external_write_while_a_command_runs_is_attributed_to_it() {
    // The documented false-negative window: indistinguishable from its write.
    let h = Harness::new().await;
    looping(&h, "{ trigger: comments.added }", "sleep 1").await;
    h.sidecar(SIDECAR, &doc(&[("c-1", "hi")]));
    h.until("the run to start", || !h.runs("w").is_empty())
        .await;
    h.sidecar(SIDECAR, &doc(&[("c-9", "during")]));
    h.wait_runs("w", 1).await;
    h.stays_at("w", 1).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_burst_of_occurrences_is_capped_with_one_skipped_run() {
    let h = Harness::new().await;
    h.register(vec![comments("lapis-comments", "comments.added")]);
    h.write_workflow(
        "w",
        "plugin: { trigger: comments.added }",
        super::plugin_triggers::LOG,
    );
    h.approve("w");
    h.ready().await;
    for n in 0..25 {
        h.sidecar(
            &format!(".lapis/comments/f{n}.json"),
            &doc(&[(&format!("c-{n}"), "x")]),
        );
    }
    h.observe().await;
    h.stays_at("w", 21).await;
    let limited: Vec<_> = h
        .runs("w")
        .into_iter()
        .filter(|run| h.evidence(run).contains("rate limit"))
        .collect();
    assert_eq!(limited.len(), 1);
    assert_eq!(limited[0].status, WorkflowRunStatus::Skipped);
}
