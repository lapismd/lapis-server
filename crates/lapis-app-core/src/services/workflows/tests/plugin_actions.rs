//! SRV-WFL-031 to SRV-WFL-038 against a real vault, engine and a fake native provider.
use lapis_app_protocol::workflows::*;
use serde_json::{Value, json};

use super::Harness;
use super::fake_operations::{Fake, Mode, registry};
use std::sync::Arc;
use std::time::Duration;

use super::plugin_triggers::doc;
use crate::services::plugin_operations::OperationRegistry;

pub(super) fn echo(id: &str) -> Value {
    json!({
        "plugin_id": "demo", "id": id, "operation": "echo", "title": "Echo",
        "input": {
            "text": {"type": "string", "required": true},
            "count": {"type": "number"},
            "flag": {"type": "boolean"}
        }
    })
}

pub(super) fn write(id: &str) -> Value {
    json!({
        "plugin_id": "demo", "id": id, "operation": "write", "title": "Write",
        "input": { "text": {"type": "string", "required": true}, "version": {"type": "string"} }
    })
}

impl Harness {
    pub(super) fn register_actions(&self, actions: Vec<Value>) {
        let actions = actions
            .into_iter()
            .map(|value| serde_json::from_value(value).expect("wire declaration"))
            .collect();
        let WorkflowValue::Done {} = self.call(WorkflowCommand::RegisterPluginActions { actions })
        else {
            panic!("done")
        };
    }

    pub(super) fn registered_actions(&self) -> Vec<String> {
        let WorkflowValue::PluginActions { actions } = self.call(WorkflowCommand::PluginActions {})
        else {
            panic!("plugin_actions")
        };
        actions.into_iter().map(|action| action.id).collect()
    }
}

const STEP: &str = "  - id: act\n    plugin-action: { action: demo.echo, input: { text: hi } }\n";

#[tokio::test(flavor = "multi_thread")]
async fn an_unregistered_action_is_a_definition_problem_and_never_runs() {
    let h = Harness::with_operations(Some(registry(&Fake::new(1)))).await;
    h.write_workflow("w", "manual", STEP);
    let summary = h.summary("w");
    let problem = summary.problem.expect("unknown action");
    assert!(
        problem.contains("action `act`: unknown plugin action `demo.echo`"),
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

#[tokio::test(flavor = "multi_thread")]
async fn registration_replaces_the_set_resolves_it_and_survives_a_restart() {
    let mut h = Harness::with_operations(Some(registry(&Fake::new(1)))).await;
    h.write_workflow("w", "manual", STEP);
    h.register_actions(vec![echo("demo.echo"), write("demo.write")]);
    assert_eq!(h.registered_actions(), ["demo.echo", "demo.write"]);
    assert_eq!(h.summary("w").problem, None);
    h.register_actions(vec![write("demo.write")]);
    assert_eq!(h.registered_actions(), ["demo.write"]);
    assert!(h.summary("w").problem.is_some());
    h.register_actions(vec![echo("demo.echo")]);
    h.restart().await;
    assert_eq!(h.registered_actions(), ["demo.echo"]);
    assert_eq!(h.summary("w").problem, None);
    let file = h.state.path().join(format!("{}.plugin-actions.json", h.id));
    assert!(file.exists(), "{}", file.display());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_declaration_that_does_not_resolve_is_refused_with_a_reason_on_the_workflow() {
    let h = Harness::with_operations(Some(registry(&Fake::new(1)))).await;
    let mut missing = echo("demo.echo");
    missing["operation"] = json!("nope");
    h.register_actions(vec![missing]);
    assert!(h.registered_actions().is_empty());
    h.write_workflow("w", "manual", STEP);
    let problem = h.summary("w").problem.unwrap();
    assert!(
        problem.contains("was refused") && problem.contains("demo.nope"),
        "{problem}"
    );
    let mut bad_type = echo("demo.echo");
    bad_type["input"]["count"] = json!({"type": "string"});
    h.register_actions(vec![bad_type]);
    let problem = h.summary("w").problem.unwrap();
    assert!(
        problem.contains("input `count` is declared string"),
        "{problem}"
    );
    let mut unrequired = echo("demo.echo");
    unrequired["input"]["text"] = json!({"type": "string"});
    h.register_actions(vec![unrequired]);
    let problem = h.summary("w").problem.unwrap();
    assert!(problem.contains("must be declared required"), "{problem}");
}

#[tokio::test(flavor = "multi_thread")]
async fn without_native_operations_every_declaration_is_refused() {
    let h = Harness::new().await;
    h.register_actions(vec![echo("demo.echo")]);
    assert!(h.registered_actions().is_empty());
    h.write_workflow("w", "manual", STEP);
    let problem = h.summary("w").problem.unwrap();
    assert!(
        problem.contains("this host has no native operations"),
        "{problem}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn an_id_declared_by_two_plugins_is_refused_for_both() {
    let h = Harness::with_operations(Some(registry(&Fake::new(1)))).await;
    let mut other = echo("demo.echo");
    other["plugin_id"] = json!("lapis-demo");
    h.register_actions(vec![echo("demo.echo"), other]);
    assert!(h.registered_actions().is_empty());
    h.write_workflow("w", "manual", STEP);
    let problem = h.summary("w").problem.unwrap();
    assert!(problem.contains("declared more than once"), "{problem}");
}

#[tokio::test(flavor = "multi_thread")]
async fn definition_inputs_are_validated_literally_and_templates_wait_for_run_time() {
    let h = Harness::with_operations(Some(registry(&Fake::new(1)))).await;
    h.register_actions(vec![echo("demo.echo")]);
    let cases = [
        ("{ text: hi, nope: 1 }", Some("unknown input `nope`")),
        ("{ count: 1 }", Some("needs the input `text`")),
        ("{ text: hi, count: many }", Some("must be a number")),
        ("{ text: hi, count: \"${{ event.kind }}\" }", None),
        ("{ text: hi, count: 3, flag: true }", None),
    ];
    for (input, problem) in cases {
        h.write_workflow(
            "w",
            "manual",
            &format!("  - id: act\n    plugin-action: {{ action: demo.echo, input: {input} }}\n"),
        );
        match problem {
            Some(needle) => {
                let found = h.summary("w").problem.unwrap_or_default();
                assert!(
                    found.starts_with("action `act`: ") && found.contains(needle),
                    "{input}: {found}"
                );
            }
            None => assert_eq!(h.summary("w").problem, None, "{input}"),
        }
    }
}

async fn ready(version: u32) -> (Harness, Arc<Fake>) {
    let fake = Fake::new(version);
    let h = Harness::with_operations(Some(registry(&fake))).await;
    h.register_actions(vec![echo("demo.echo"), write("demo.write")]);
    h.ready().await;
    (h, fake)
}

impl Harness {
    /// Approves and starts `w`, then waits for its single finished run.
    async fn run_once(&self) -> WorkflowRun {
        self.approve("w");
        let WorkflowValue::Started { .. } = self.call(WorkflowCommand::Run {
            workflow: "w".into(),
        }) else {
            panic!("started")
        };
        self.wait_runs("w", 1).await;
        self.runs("w").remove(0)
    }

    fn notes(&self, run: &WorkflowRun) -> Vec<String> {
        let evidence: Vec<Value> = serde_json::from_str(&self.evidence(run)).unwrap();
        evidence
            .iter()
            .filter(|row| row["data"]["kind"] == "note")
            .map(|row| row["data"]["text"].as_str().unwrap().to_string())
            .collect()
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_plugin_trigger_payload_reaches_the_operation_as_typed_input() {
    let (h, fake) = ready(1).await;
    h.register(vec![json!({
        "plugin_id": "lapis-comments", "id": "comments.added", "title": "Added",
        "source": { "glob": ".lapis/comments/*.json" },
        "rule": { "kind": "array-item-added", "path": "comments[]", "key": "id" },
        "payload": {
            "commentId": { "from": "$item.id", "type": "string" },
            "n": { "from": "$item.n", "type": "number" }
        }
    })]);
    h.write_workflow(
        "w",
        "plugin: { trigger: comments.added }",
        "  - id: act\n    plugin-action:\n      action: demo.echo\n      input:\n        text: \"${{ event.payload.commentId }}\"\n        count: \"${{ event.payload.n }}\"\n",
    );
    h.approve("w");
    h.sidecar(".lapis/comments/n1.json", &doc(&[("c1", "first")]));
    h.observe().await;
    let item = |id: &str, n: i64| json!({"id": id, "text": "t", "resolved": false, "n": n});
    h.sidecar(
        ".lapis/comments/n1.json",
        &json!({"notePath": "a.md", "comments": [item("c1", 1), item("c2", 7)]}).to_string(),
    );
    h.wait_runs("w", 1).await;
    assert_eq!(h.runs("w")[0].status, WorkflowRunStatus::Completed);
    assert_eq!(
        fake.calls(),
        [("echo".to_string(), json!({"text": "c2", "count": 7}))]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_later_step_chains_on_an_earlier_output_and_the_run_date() {
    let (h, fake) = ready(1).await;
    h.write_workflow(
        "w",
        "manual",
        "  - id: get\n    plugin-action: { action: demo.echo, input: { text: v1, count: 4 } }\n  - id: put\n    plugin-action:\n      action: demo.write\n      input:\n        text: \"${{ run.local_date }}\"\n        version: \"${{ steps.get.output.echo }}\"\n",
    );
    let run = h.run_once().await;
    assert_eq!(
        run.status,
        WorkflowRunStatus::Completed,
        "{}",
        h.evidence(&run)
    );
    let calls = fake.calls();
    assert_eq!(
        calls[0],
        ("echo".to_string(), json!({"text": "v1", "count": 4}))
    );
    assert_eq!(calls[1].0, "write");
    assert_eq!(calls[1].1["version"], "v1");
    let date = calls[1].1["text"].as_str().unwrap();
    assert_eq!(date.len(), 10, "{date}");
    assert_eq!(&date[4..5], "-");
}

#[tokio::test(flavor = "multi_thread")]
async fn evidence_names_the_operation_and_grant_but_never_input_values() {
    let (h, _fake) = ready(3).await;
    h.write_workflow(
        "w",
        "manual",
        "  - id: act\n    plugin-action: { action: demo.echo, input: { text: hunter2-token } }\n",
    );
    let run = h.run_once().await;
    assert_eq!(run.status, WorkflowRunStatus::Completed);
    let notes = h.notes(&run).join("\n");
    assert!(
        notes.contains("`act` started") || notes.contains("`demo.echo` started"),
        "{notes}"
    );
    assert!(
        notes.contains("operation `demo.echo` version 3 (read)"),
        "{notes}"
    );
    assert!(
        notes.contains("inputs [text]") && notes.contains("grant "),
        "{notes}"
    );
    assert!(notes.contains("succeeded after"), "{notes}");
    assert!(!notes.contains("hunter2-token"), "{notes}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_rendered_value_of_the_wrong_type_fails_the_step_before_the_call() {
    let (h, fake) = ready(1).await;
    h.write_workflow(
        "w",
        "manual",
        "  - id: act\n    plugin-action: { action: demo.echo, input: { text: x, count: \"${{ run.id }}\" } }\n",
    );
    let run = h.run_once().await;
    assert_eq!(run.status, WorkflowRunStatus::Failed);
    assert!(
        h.evidence(&run).contains("must be a number"),
        "{}",
        h.evidence(&run)
    );
    assert!(fake.calls().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_write_with_an_unknown_effect_is_not_retried_but_a_not_started_one_is() {
    let (h, fake) = ready(1).await;
    h.write_workflow(
        "w",
        "manual",
        "  - id: act\n    plugin-action: { action: demo.write, input: { text: x } }\n    retry: { max: 2 }\n",
    );
    fake.set(Mode::Unknown);
    let run = h.run_once().await;
    assert_eq!(run.status, WorkflowRunStatus::Failed);
    assert_eq!(fake.calls().len(), 1, "{}", h.evidence(&run));
    let notes = h.notes(&run).join("\n");
    assert!(notes.contains("is not retried"), "{notes}");
    assert!(!notes.contains("retrying"), "{notes}");
    assert!(h.evidence(&run).contains("OutcomeUnknown"));

    fake.calls.lock().unwrap().clear();
    fake.set(Mode::NotStarted);
    h.call(WorkflowCommand::Run {
        workflow: "w".into(),
    });
    h.wait_runs("w", 2).await;
    assert_eq!(fake.calls().len(), 3, "a not-started failure follows retry");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_timeout_ends_the_step_and_records_that_the_write_may_have_happened() {
    let (h, fake) = ready(1).await;
    h.write_workflow(
        "w",
        "manual",
        "  - id: act\n    plugin-action: { action: demo.write, input: { text: x } }\n    timeout: 300ms\n",
    );
    fake.set(Mode::Sleep(Duration::from_millis(1500)));
    let run = h.run_once().await;
    assert_eq!(run.status, WorkflowRunStatus::Failed);
    assert!(h.evidence(&run).contains("timed out"));
    assert!(h.notes(&run).join("\n").contains("effect may be unknown"));
}

#[tokio::test(flavor = "multi_thread")]
async fn cancelling_a_run_cancels_the_step() {
    let (h, fake) = ready(1).await;
    h.write_workflow(
        "w",
        "manual",
        "  - id: act\n    plugin-action: { action: demo.write, input: { text: x } }\n",
    );
    h.approve("w");
    fake.set(Mode::Sleep(Duration::from_millis(1500)));
    let WorkflowValue::Started { run_id } = h.call(WorkflowCommand::Run {
        workflow: "w".into(),
    }) else {
        panic!("started")
    };
    h.until("the call", || !fake.calls().is_empty()).await;
    h.call(WorkflowCommand::Cancel { run_id });
    h.until("the run to end cancelled", || {
        h.runs("w")[0].status == WorkflowRunStatus::Cancelled
    })
    .await;
    let run = h.runs("w").remove(0);
    assert!(h.notes(&run).join("\n").contains("effect may be unknown"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_changed_operation_version_withdraws_approval() {
    let (h, _fake) = ready(1).await;
    h.write_workflow(
        "w",
        "manual",
        "  - id: act\n    plugin-action: { action: demo.echo, input: { text: x } }\n",
    );
    h.approve("w");
    let before = h.summary("w");
    assert!(before.approved);
    // The host now offers version 2 of the same operations.
    let next = Fake::new(2);
    h.runtime.bind_workflow_operations(registry(&next));
    let after = h.summary("w");
    assert_eq!(after.problem, None, "the action still resolves");
    assert_ne!(after.fingerprint, before.fingerprint);
    assert!(
        !after.approved,
        "approval does not survive a contract change"
    );
    let run_id = match h.call(WorkflowCommand::Run {
        workflow: "w".into(),
    }) {
        WorkflowValue::Started { run_id } => run_id,
        _ => panic!("started"),
    };
    h.wait_runs("w", 1).await;
    let run = h.runs("w").remove(0);
    assert_eq!(run.id, run_id);
    assert_eq!(run.status, WorkflowRunStatus::Skipped);
    assert!(next.calls().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_run_is_refused_when_the_operation_is_no_longer_offered() {
    let (h, fake) = ready(1).await;
    h.write_workflow(
        "w",
        "manual",
        "  - id: act\n    plugin-action: { action: demo.echo, input: { text: x } }\n",
    );
    h.approve("w");
    h.runtime
        .bind_workflow_operations(Arc::new(OperationRegistry::default()));
    let problem = h.summary("w").problem.expect("no longer resolves");
    assert!(problem.contains("does not exist on this host"), "{problem}");
    assert!(
        h.client
            .workflows(WorkflowCommand::Run {
                workflow: "w.yml".into()
            })
            .is_err()
    );
    assert!(fake.calls().is_empty());
}
