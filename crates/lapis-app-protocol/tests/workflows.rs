use lapis_app_protocol::workflows::*;
use serde_json::json;
use ts_rs::{Config, TS};

fn round_trip<T: serde::de::DeserializeOwned + serde::Serialize>(value: serde_json::Value) {
    let parsed: T = serde_json::from_value(value.clone()).expect("parses");
    assert_eq!(serde_json::to_value(parsed).unwrap(), value);
}

#[test]
fn every_command_round_trips() {
    for value in [
        json!({"kind":"list"}),
        json!({"kind":"runs"}),
        json!({"kind":"runs","workflow":"Nightly"}),
        json!({"kind":"run","workflow":"Nightly"}),
        json!({"kind":"cancel","run_id":"r1"}),
        json!({"kind":"evidence","run_id":"r1","after":0,"limit":100}),
        json!({"kind":"approve","workflow":"Nightly","fingerprint":"abc"}),
        json!({"kind":"revoke","workflow":"Nightly"}),
        json!({"kind":"criteria_preview","criteria":{"kind":"filters","filters":{"and":[{"column":"file.name","op":"=","value":"a"}]}}}),
        json!({"kind":"criteria_preview","criteria":{"kind":"sql","sql":"SELECT path FROM notes"},"limit":5}),
        json!({"kind":"evaluate_condition","source":"event.count > 1"}),
        json!({"kind":"evaluate_condition","source":"steps.get.output.n == 2","scope_sample":{"event":{"count":3},"steps":{"get":{"output":{"n":2}}}}}),
        json!({"kind":"plugin_triggers"}),
        json!({"kind":"register_plugin_triggers","triggers":[]}),
        json!({"kind":"register_plugin_triggers","triggers":[trigger()]}),
        json!({"kind":"plugin_actions"}),
        json!({"kind":"register_plugin_actions","actions":[]}),
        json!({"kind":"register_plugin_actions","actions":[action()]}),
    ] {
        round_trip::<WorkflowCommand>(value);
    }
}

fn trigger() -> serde_json::Value {
    json!({"plugin_id":"lapis-comments","id":"comments.resolved","title":"Resolved",
        "source":{"glob":".lapis/comments/*.json"},
        "rule":{"kind":"field-changed","path":"comments[]","key":"id","field":"resolved","from":null,"to":true},
        "payload":{"commentId":{"from":"$item.id","type":"string"}}})
}

#[test]
fn plugin_trigger_declarations_keep_null_filters_and_refuse_unknown_shapes() {
    round_trip::<WorkflowValue>(json!({"kind":"plugin_triggers","triggers":[trigger()]}));
    let mut absent = trigger();
    absent["rule"].as_object_mut().unwrap().remove("from");
    round_trip::<PluginTriggerDeclaration>(absent);
    for edit in [
        |v: &mut serde_json::Value| {
            v["code"] = json!("x");
        },
        |v: &mut serde_json::Value| {
            v["rule"]["kind"] = json!("array-item-moved");
        },
        |v: &mut serde_json::Value| {
            v["rule"]["to"] = json!([1]);
        },
        |v: &mut serde_json::Value| {
            v["payload"]["commentId"]["type"] = json!("object");
        },
        |v: &mut serde_json::Value| {
            v["payload"]["commentId"]["extra"] = json!(1);
        },
        |v: &mut serde_json::Value| {
            v.as_object_mut().unwrap().remove("source");
        },
        |v: &mut serde_json::Value| {
            v.as_object_mut().unwrap().remove("rule");
        },
        |v: &mut serde_json::Value| {
            v.as_object_mut().unwrap().remove("plugin_id");
        },
    ] {
        let mut value = trigger();
        edit(&mut value);
        assert!(
            serde_json::from_value::<PluginTriggerDeclaration>(value.clone()).is_err(),
            "{value}"
        );
    }
}

fn action() -> serde_json::Value {
    json!({"plugin_id":"lapis-tasks","id":"tasks.add","operation":"add-task","title":"Add a task",
        "description":"Adds a task to a note.",
        "input":{
            "path":{"type":"string","required":true,"description":"Note path"},
            "priority":{"type":"number"},
            "urgent":{"type":"boolean","required":false}}})
}

#[test]
fn plugin_action_declarations_round_trip_and_refuse_unknown_shapes() {
    round_trip::<WorkflowValue>(json!({"kind":"plugin_actions","actions":[action()]}));
    round_trip::<PluginActionDeclaration>(action());
    for edit in [
        |v: &mut serde_json::Value| {
            v["code"] = json!("x");
        },
        |v: &mut serde_json::Value| {
            v["input"]["path"]["type"] = json!("object");
        },
        |v: &mut serde_json::Value| {
            v["input"]["path"]["type"] = json!("String");
        },
        |v: &mut serde_json::Value| {
            v["input"]["path"]["default"] = json!("x");
        },
        |v: &mut serde_json::Value| {
            v.as_object_mut().unwrap().remove("operation");
        },
        |v: &mut serde_json::Value| {
            v.as_object_mut().unwrap().remove("input");
        },
        |v: &mut serde_json::Value| {
            v.as_object_mut().unwrap().remove("plugin_id");
        },
    ] {
        let mut value = action();
        edit(&mut value);
        assert!(
            serde_json::from_value::<PluginActionDeclaration>(value.clone()).is_err(),
            "{value}"
        );
    }
}

#[test]
fn commands_refuse_unknown_fields_and_missing_inputs() {
    for value in [
        json!({"kind":"run","workflow":"w","command":"rm -rf /"}),
        json!({"kind":"run","workflow":"w","cwd":"/"}),
        json!({"kind":"list","vault_id":"x"}),
        json!({"kind":"evidence","run_id":"r","after":0}),
        json!({"kind":"approve","workflow":"w"}),
        json!({"kind":"bogus"}),
        json!({"kind":"criteria_preview","criteria":{"kind":"sql","sql":"SELECT 1","extra":1}}),
        json!({"kind":"criteria_preview","criteria":{"kind":"sql","sql":"SELECT 1"},"cwd":"/"}),
        json!({"kind":"criteria_preview","criteria":{"kind":"formula","text":"a"}}),
        json!({"kind":"criteria_preview"}),
        json!({"kind":"evaluate_condition"}),
        json!({"kind":"evaluate_condition","source":"true","scope_sample":{"other":1}}),
        json!({"kind":"evaluate_condition","source":"true","cwd":"/"}),
        json!({"kind":"register_plugin_triggers"}),
        json!({"kind":"plugin_triggers","triggers":[]}),
        json!({"kind":"register_plugin_actions"}),
        json!({"kind":"plugin_actions","actions":[]}),
    ] {
        assert!(
            serde_json::from_value::<WorkflowCommand>(value.clone()).is_err(),
            "{value}"
        );
    }
}

#[test]
fn values_round_trip_with_optional_fields_omitted_or_present() {
    round_trip::<WorkflowValue>(json!({"kind":"workflows","workflows":[
        {"name":"Nightly","path":".lapis/workflows/nightly.yml","enabled":true,
         "fingerprint":"abc","approved":false,"triggers":["manual","schedule"],"actions":2},
        {"name":"broken.yml","path":".lapis/workflows/broken.yml","enabled":false,
         "approved":false,"triggers":[],"actions":0,"problem":"duplicate action id `a` (line 6)"}
    ]}));
    round_trip::<WorkflowValue>(json!({"kind":"runs","runs":[
        {"id":"r1","workflow":"Nightly","status":"cancel_requested","trigger":"manual","created_ms":10},
        {"id":"r2","workflow":"Nightly","status":"completed","trigger":"manual","created_ms":10,"finished_ms":20}
    ]}));
    round_trip::<WorkflowValue>(json!({"kind":"started","run_id":"r1"}));
    round_trip::<WorkflowValue>(json!({"kind":"done"}));
    round_trip::<WorkflowValue>(
        json!({"kind":"condition_evaluated","result":{"status":"ok","value":false}}),
    );
    round_trip::<WorkflowValue>(
        json!({"kind":"condition_evaluated","result":{"status":"error","kind":"syntax","message":"unexpected `)`","offset":7}}),
    );
    round_trip::<WorkflowValue>(
        json!({"kind":"condition_evaluated","result":{"status":"error","kind":"limit","message":"step budget exceeded"}}),
    );
    round_trip::<WorkflowValue>(json!({"kind":"criteria_preview","preview":{
        "paths":["a.md"],"total":3,"truncated":true,"sample":[{"path":"a.md","name":"a"}]}}));
    round_trip::<WorkflowValue>(
        json!({"kind":"evidence","page":{"run_id":"r1","next_cursor":3,"finished":false,
        "evidence":[
            {"sequence":1,"at_ms":5,"data":{"kind":"step","step":"a","status":"running"}},
            {"sequence":2,"at_ms":6,"data":{"kind":"log","step":"a","stream":"stdout","text":"hi\n"}},
            {"sequence":3,"at_ms":7,"data":{"kind":"note","text":"the commands are not approved"}}
        ]}}),
    );
}

#[test]
fn the_page_limit_is_published_and_typescript_covers_every_type() {
    assert_eq!(WORKFLOW_EVIDENCE_PAGE_LIMIT, 500);
    assert_eq!(WORKFLOW_PREVIEW_LIMIT, 500);
    let config = Config::default();
    let declarations = [
        WorkflowCommand::decl(&config),
        WorkflowValue::decl(&config),
        WorkflowEvidencePage::decl(&config),
        WorkflowEvidenceData::decl(&config),
        WorkflowCriteria::decl(&config),
        WorkflowCriteriaPreview::decl(&config),
        PluginActionDeclaration::decl(&config),
        PluginActionInput::decl(&config),
    ]
    .join("\n");
    for needle in [
        "WorkflowCommand",
        "\"evidence\"",
        "next_cursor: number",
        "\"cancel_requested\"",
        "\"criteria_preview\"",
        "WorkflowCriteriaPreview",
        "truncated: boolean",
    ] {
        let all = format!("{declarations}{}", WorkflowRunStatus::decl(&config));
        assert!(all.contains(needle), "missing {needle}");
    }
}
