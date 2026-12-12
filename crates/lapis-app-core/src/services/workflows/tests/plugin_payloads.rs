//! SRV-WFL-029 and SRV-WFL-030: own writes, hostile payloads and payload errors.
use lapis_app_protocol::workflows::*;
use lapis_workflow_core::run::OwnWrite;
use serde_json::json;

use super::Harness;
use super::plugin_triggers::{comment_workflow, comments, doc};

#[tokio::test(flavor = "multi_thread")]
async fn a_workflows_own_write_is_ignored_unless_it_opts_in() {
    let h = Harness::new().await;
    h.register(vec![comments("lapis-comments", "comments.added")]);
    comment_workflow(&h, "{ trigger: comments.added }").await;
    let own = OwnWrite {
        run_id: "r".into(),
        workflow: "w".into(),
        chain_depth: 0,
    };
    let text = doc(&[("c1", "mine")]);
    h.core_own_writes(".lapis/comments/n1.json", &text, own.clone());
    h.sidecar(".lapis/comments/n1.json", &text);
    h.observe().await;
    h.stays_at("w", 0).await;
    // The same write by another workflow's run is an ordinary change for this one.
    let other = OwnWrite {
        workflow: "other".into(),
        ..own
    };
    let text = doc(&[("c1", "mine"), ("c2", "theirs")]);
    h.core_own_writes(".lapis/comments/n1.json", &text, other);
    h.sidecar(".lapis/comments/n1.json", &text);
    h.wait_runs("w", 1).await;
    assert_eq!(h.log(), ["c2"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_opted_in_own_write_runs_one_chain_level_deeper() {
    let h = Harness::new().await;
    h.register(vec![comments("lapis-comments", "comments.added")]);
    comment_workflow(&h, "{ trigger: comments.added, include_own_writes: true }").await;
    let own = OwnWrite {
        run_id: "r".into(),
        workflow: "w".into(),
        chain_depth: 2,
    };
    let text = doc(&[("c1", "mine")]);
    h.core_own_writes(".lapis/comments/n1.json", &text, own);
    h.sidecar(".lapis/comments/n1.json", &text);
    h.wait_runs("w", 1).await;
    let run = &h.runs("w")[0];
    assert_eq!(run.status, WorkflowRunStatus::Completed);
}

#[tokio::test(flavor = "multi_thread")]
async fn hostile_payload_text_reaches_a_command_as_one_literal_argument() {
    let h = Harness::new().await;
    h.register(vec![comments("lapis-comments", "comments.added")]);
    h.write_workflow(
        "w",
        "plugin: { trigger: comments.added }",
        "  - id: log\n    run: \"printf '%s\\\\n' ${{ event.payload.text }} >> events.log\"\n",
    );
    h.approve("w");
    h.ready().await;
    let hostile = "$(touch pwned); `touch pwned2` ${{ run.id }} '; touch pwned3 #";
    h.sidecar(".lapis/comments/n1.json", &doc(&[("c1", hostile)]));
    h.wait_runs("w", 1).await;
    assert_eq!(h.runs("w")[0].status, WorkflowRunStatus::Completed);
    assert_eq!(h.log(), [hostile]);
    for marker in ["pwned", "pwned2", "pwned3"] {
        assert!(
            !h.vault_dir.path().join(marker).exists(),
            "{marker} was created"
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_mistyped_payload_value_drops_the_occurrence_and_records_the_error() {
    let h = Harness::new().await;
    let mut numeric = comments("lapis-comments", "comments.added");
    numeric["payload"] = json!({ "commentId": { "from": "$item.id", "type": "number" } });
    h.register(vec![numeric]);
    comment_workflow(&h, "{ trigger: comments.added }").await;
    h.sidecar(".lapis/comments/n1.json", &doc(&[("c1", "a")]));
    h.wait_runs("w", 1).await;
    let run = &h.runs("w")[0];
    assert_eq!(run.status, WorkflowRunStatus::Skipped);
    assert!(
        h.evidence(run).contains("payload `commentId`"),
        "{}",
        h.evidence(run)
    );
    assert!(h.log().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_plugin_action_is_a_definition_problem_and_never_runs() {
    let h = Harness::new().await;
    h.write_workflow(
        "w",
        "manual",
        "  - id: act\n    plugin-action: { action: comments.resolve, input: { id: \"c1\" } }\n",
    );
    let summary = h.summary("w");
    let problem = summary.problem.expect("unknown action");
    assert!(
        problem.contains("unknown plugin action `comments.resolve`"),
        "{problem}"
    );
    assert!(!summary.enabled && summary.fingerprint.is_none());
    let error = h
        .client
        .workflows(WorkflowCommand::Run {
            workflow: "w.yml".into(),
        })
        .expect_err("refused");
    assert_eq!(error.code(), lapis_app_protocol::ErrorCode::InvalidRequest);
}
