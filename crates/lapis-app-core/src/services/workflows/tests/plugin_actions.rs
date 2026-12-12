//! SRV-WFL-031 to SRV-WFL-036 against a real vault, engine and a fake native provider.
use lapis_app_protocol::workflows::*;
use serde_json::{Value, json};

use super::Harness;
use super::fake_operations::{Fake, registry};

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
