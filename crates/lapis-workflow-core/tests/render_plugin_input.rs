//! SRV-WFL-034: plugin action input renders as data, never re-expanded.
use lapis_workflow_core::definition::parse_definition;
use lapis_workflow_core::expr::Limits;
use lapis_workflow_core::render::{render_action, scope_for};
use lapis_workflow_core::run::TriggerEvent;
use serde_json::json;

fn rendered(step: &str, payload: serde_json::Value) -> serde_json::Value {
    let definition = parse_definition(&format!(
        "name: w\non:\n  - manual\nactions:\n  - id: a\n{step}"
    ))
    .unwrap();
    let event = TriggerEvent {
        kind: "plugin".into(),
        payload: json!({ "payload": payload }),
    };
    let scope = scope_for("w", "run-1", &event, &json!({"id": "v"}));
    let action = render_action(&definition.actions[0], &scope, &Limits::default()).unwrap();
    match action.plugin_action {
        Some(plugin) => serde_json::to_value(plugin.input).unwrap(),
        None => action.with["input"].clone(),
    }
}

#[test]
fn a_whole_value_template_keeps_its_type_and_mixed_text_is_a_string() {
    let input = rendered(
        "    plugin-action:\n      action: a.b\n      input:\n        count: \"${{ event.payload.count }}\"\n        flag: \"${{ event.payload.flag }}\"\n        text: \"n=${{ event.payload.count }}\"\n        plain: 7\n",
        json!({"count": 5, "flag": true}),
    );
    assert_eq!(
        input,
        json!({"count": 5, "flag": true, "text": "n=5", "plain": 7})
    );
}

#[test]
fn rendered_text_is_data_and_is_never_expanded_again() {
    let hostile = "${{ event.payload.secret }} $(rm -rf /)";
    let input = rendered(
        "    plugin-action:\n      action: a.b\n      input: { id: \"${{ event.payload.id }}\" }\n",
        json!({"id": hostile, "secret": "s3cret"}),
    );
    assert_eq!(input["id"], json!(hostile));
}

#[test]
fn the_uses_form_renders_nested_input_too() {
    let input = rendered(
        "    uses: plugin-action\n    with:\n      action: a.b\n      input: { n: \"${{ event.payload.n }}\" }\n",
        json!({"n": 3}),
    );
    assert_eq!(input, json!({"n": 3}));
}
