//! SRV-WFL-032: action declaration validation, ownership, duplicates and resolution.
use lapis_workflow_core::plugin::{
    ActionDeclaration, ActionRegistry, MAX_PLUGIN_ACTIONS, NO_OPERATIONS, OperationCatalog,
    OperationShape, coerce_inputs, validate_action,
};
use serde_json::{Value, json};

struct Catalog;

impl OperationCatalog for Catalog {
    fn shape(&self, key: &str) -> Option<OperationShape> {
        let types = |names: &[&str]| names.iter().map(|n| (*n).to_string()).collect();
        match key {
            "lapis-tasks.add-task" => Some(OperationShape {
                version: 2,
                write: true,
                properties: [
                    ("path".to_string(), types(&["string"])),
                    ("priority".to_string(), types(&["integer"])),
                    ("urgent".to_string(), types(&["boolean"])),
                    ("note".to_string(), types(&["string", "null"])),
                ]
                .into(),
                required: ["path".to_string()].into(),
            }),
            "lapis-tasks.list-tasks" => Some(OperationShape {
                version: 1,
                write: false,
                properties: Default::default(),
                required: Default::default(),
            }),
            _ => None,
        }
    }
}

fn declaration(id: &str, operation: &str) -> Value {
    json!({
        "plugin_id": "lapis-tasks", "id": id, "operation": operation, "title": "Add a task",
        "input": { "path": { "type": "string", "required": true }, "priority": { "type": "number" } }
    })
}

type Edit = Box<dyn FnOnce(&mut Value)>;

fn parse(value: Value) -> ActionDeclaration {
    serde_json::from_value(value).expect("declaration parses")
}

fn build(values: Vec<Value>) -> ActionRegistry {
    ActionRegistry::build(values.into_iter().map(parse).collect(), Some(&Catalog))
}

fn refusal(edit: impl FnOnce(&mut Value)) -> String {
    let mut value = declaration("tasks.add", "add-task");
    edit(&mut value);
    let registry = build(vec![value]);
    registry
        .refused()
        .values()
        .next()
        .cloned()
        .unwrap_or_else(|| panic!("accepted"))
}

#[test]
fn a_resolved_declaration_is_accepted_under_either_namespace() {
    let registry = build(vec![
        declaration("tasks.add", "add-task"),
        declaration("lapis-tasks.add2", "add-task"),
    ]);
    assert_eq!(registry.accepted().count(), 2);
    let resolved = registry.get("tasks.add").unwrap();
    assert_eq!(resolved.operation_key, "lapis-tasks.add-task");
    assert_eq!(resolved.binding(), "lapis-tasks.add-task@2:write");
    assert!(registry.problem("tasks.add").is_none());
    assert_eq!(
        registry.problem("tasks.other").unwrap(),
        "unknown plugin action `tasks.other`"
    );
}

#[test]
fn static_validation_matches_the_manifest_limits() {
    let cases: [(&str, Edit); 9] = [
        ("not owned", Box::new(|v| v["id"] = json!("other.add"))),
        ("namespace", Box::new(|v| v["id"] = json!("nodot"))),
        (
            "lowercase namespace",
            Box::new(|v| v["id"] = json!("Tasks.add")),
        ),
        (
            "operation",
            Box::new(|v| v["operation"] = json!("Add_Task")),
        ),
        ("`title`", Box::new(|v| v["title"] = json!(""))),
        ("`title`", Box::new(|v| v["title"] = json!("t".repeat(129)))),
        (
            "`description`",
            Box::new(|v| v["description"] = json!("d".repeat(1025))),
        ),
        (
            "not a valid input name",
            Box::new(|v| v["input"]["Bad-Name"] = json!({"type": "string"})),
        ),
        (
            "description is longer",
            Box::new(|v| v["input"]["path"]["description"] = json!("d".repeat(513))),
        ),
    ];
    for (needle, edit) in cases {
        let reason = refusal(edit);
        assert!(reason.contains(needle), "{needle}: {reason}");
    }
    let mut many = declaration("tasks.add", "add-task");
    for index in 0..17 {
        many["input"][format!("name{index}")] = json!({"type": "string"});
    }
    assert!(
        validate_action(&parse(many))
            .unwrap_err()
            .contains("more than 16")
    );
}

#[test]
fn unknown_keys_and_types_do_not_deserialize() {
    for edit in [
        |v: &mut Value| v["extra"] = json!(1),
        |v: &mut Value| v["input"]["path"]["type"] = json!("object"),
        |v: &mut Value| v["input"]["path"]["default"] = json!("x"),
    ] {
        let mut value = declaration("tasks.add", "add-task");
        edit(&mut value);
        assert!(serde_json::from_value::<ActionDeclaration>(value).is_err());
    }
}

#[test]
fn a_plugin_is_capped_at_sixteen_actions() {
    let declarations = (0..=MAX_PLUGIN_ACTIONS)
        .map(|index| declaration(&format!("tasks.add{index}"), "add-task"))
        .collect();
    let registry = build(declarations);
    assert_eq!(registry.accepted().count(), MAX_PLUGIN_ACTIONS);
    assert!(
        registry.refused()["tasks.add16"].contains("more than 16 actions"),
        "{:?}",
        registry.refused()
    );
}

#[test]
fn an_id_declared_by_two_plugins_is_refused_for_both() {
    let mut other = declaration("lapis-tasks.add", "add-task");
    other["plugin_id"] = json!("lapis-tasks");
    let mut shared = declaration("tasks.add", "add-task");
    shared["plugin_id"] = json!("tasks");
    let registry = build(vec![declaration("tasks.add", "add-task"), shared]);
    assert_eq!(registry.accepted().count(), 0);
    let reason = &registry.refused()["tasks.add"];
    assert!(reason.contains("`lapis-tasks` and `tasks`"), "{reason}");
    assert!(
        registry
            .problem("tasks.add")
            .unwrap()
            .contains("was refused")
    );
}

#[test]
fn resolution_checks_the_operation_input_names_types_and_required_properties() {
    let cases = [
        (
            declaration("tasks.add", "missing-op"),
            "operation `lapis-tasks.missing-op` does not exist",
        ),
        (
            {
                let mut v = declaration("tasks.add", "add-task");
                v["input"]["ghost"] = json!({"type": "string"});
                v
            },
            "input `ghost` is not an input",
        ),
        (
            {
                let mut v = declaration("tasks.add", "add-task");
                v["input"]["priority"] = json!({"type": "string"});
                v
            },
            "input `priority` is declared string but `lapis-tasks.add-task` takes integer",
        ),
        (
            {
                let mut v = declaration("tasks.add", "add-task");
                v["input"]["path"] = json!({"type": "string"});
                v
            },
            "input `path` is required by `lapis-tasks.add-task` and must be declared required",
        ),
        (
            {
                let mut v = declaration("tasks.add", "add-task");
                v["input"].as_object_mut().unwrap().remove("path");
                v
            },
            "input `path` is required",
        ),
    ];
    for (value, needle) in cases {
        let registry = build(vec![value]);
        assert_eq!(registry.accepted().count(), 0);
        let reason = &registry.refused()["tasks.add"];
        assert!(reason.contains(needle), "{needle}: {reason}");
    }
    // A nullable string and an integer both admit the declared simple type.
    let mut v = declaration("tasks.add", "add-task");
    v["input"]["note"] = json!({"type": "string"});
    v["input"]["priority"] = json!({"type": "number"});
    assert_eq!(build(vec![v]).accepted().count(), 1);
}

#[test]
fn a_host_without_native_operations_refuses_every_declaration() {
    let registry = ActionRegistry::build(vec![parse(declaration("tasks.add", "add-task"))], None);
    assert_eq!(registry.accepted().count(), 0);
    assert_eq!(registry.refused()["tasks.add"], NO_OPERATIONS);
    assert!(
        registry
            .problem("tasks.add")
            .unwrap()
            .contains(NO_OPERATIONS)
    );
}

#[test]
fn runtime_coercion_is_strict() {
    let registry = build(vec![{
        let mut v = declaration("tasks.add", "add-task");
        v["input"]["urgent"] = json!({"type": "boolean"});
        v
    }]);
    let resolved = registry.get("tasks.add").unwrap();
    let input = |value: Value| value.as_object().unwrap().clone().into_iter().collect();
    let ok = coerce_inputs(
        resolved,
        &input(json!({"path": "a.md", "priority": "42", "urgent": "true"})),
    )
    .unwrap();
    assert_eq!(ok["priority"], json!(42));
    assert_eq!(ok["urgent"], json!(true));
    assert_eq!(
        coerce_inputs(resolved, &input(json!({"path": "a.md", "priority": "1.5"}))).unwrap()["priority"],
        json!(1.5)
    );
    for (bad, needle) in [
        (
            json!({"path": "a.md", "priority": "12abc"}),
            "must be a number",
        ),
        (
            json!({"path": "a.md", "priority": " 3"}),
            "must be a number",
        ),
        (json!({"path": "a.md", "priority": ""}), "must be a number"),
        (
            json!({"path": "a.md", "priority": "NaN"}),
            "must be a number",
        ),
        (
            json!({"path": "a.md", "urgent": "yes"}),
            "must be a boolean",
        ),
        (json!({"path": "a.md", "urgent": 1}), "must be a boolean"),
        (json!({"path": 3}), "must be a string"),
        (json!({"path": null}), "must be a string"),
        (json!({"priority": 1}), "`path` is required"),
        (json!({"path": "a.md", "other": 1}), "unknown input `other`"),
    ] {
        let error = coerce_inputs(resolved, &input(bad.clone())).unwrap_err();
        assert!(error.contains(needle), "{bad}: {error}");
    }
}
