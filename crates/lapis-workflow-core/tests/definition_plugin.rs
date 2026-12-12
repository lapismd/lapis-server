//! SRV-WFL-031 and SRV-WFL-033: `plugin` triggers and `plugin-action` steps in definitions.
use lapis_workflow_core::definition::{Trigger, check_plugins, parse_definition};
use lapis_workflow_core::plugin::{
    ActionDeclaration, ActionRegistry, OperationCatalog, OperationShape, Registry,
    TriggerDeclaration,
};
use serde_json::json;

fn registry() -> Registry {
    let declaration: TriggerDeclaration = serde_json::from_value(json!({
        "plugin_id": "lapis-comments", "id": "comments.added", "title": "Added",
        "source": {"glob": ".lapis/comments/*.json"},
        "rule": {"kind":"array-item-added","path":"comments[]","key":"id"},
        "payload": {"commentId": {"from":"$item.id","type":"string"}}
    }))
    .unwrap();
    Registry::build(vec![declaration])
}

struct Catalog;

impl OperationCatalog for Catalog {
    fn shape(&self, key: &str) -> Option<OperationShape> {
        (key == "lapis-comments.resolve-comment").then(|| OperationShape {
            version: 3,
            write: true,
            properties: [
                ("id".to_string(), vec!["string".to_string()]),
                ("priority".to_string(), vec!["integer".to_string()]),
                ("urgent".to_string(), vec!["boolean".to_string()]),
            ]
            .into(),
            required: ["id".to_string()].into(),
        })
    }
}

fn actions() -> ActionRegistry {
    let declaration: ActionDeclaration = serde_json::from_value(json!({
        "plugin_id": "lapis-comments", "id": "comments.resolve", "operation": "resolve-comment",
        "title": "Resolve",
        "input": {
            "id": {"type": "string", "required": true},
            "priority": {"type": "number"},
            "urgent": {"type": "boolean"}
        }
    }))
    .unwrap();
    ActionRegistry::build(vec![declaration], Some(&Catalog))
}

fn problem_of(action: &str) -> String {
    let definition = parse_definition(&workflow("manual", action)).unwrap();
    check_plugins(&definition, &registry(), &actions()).unwrap_err()
}

fn workflow(trigger: &str, action: &str) -> String {
    format!("name: w\non:\n  - {trigger}\nactions:\n  - id: a\n{action}")
}

const RUN: &str = "    run: ls\n";

#[test]
fn a_plugin_trigger_parses_with_where_and_the_own_write_option() {
    let definition = parse_definition(&workflow(
        "plugin: { trigger: comments.added, where: \"event.payload.commentId != ''\", include_own_writes: true }",
        RUN,
    ))
    .unwrap();
    let Trigger::Plugin(plugin) = &definition.on[0] else {
        panic!("plugin trigger")
    };
    assert_eq!(plugin.trigger, "comments.added");
    assert_eq!(
        plugin.condition.as_deref(),
        Some("event.payload.commentId != ''")
    );
    assert!(plugin.include_own_writes);
    check_plugins(&definition, &registry(), &actions()).unwrap();
}

#[test]
fn malformed_plugin_triggers_are_rejected_with_a_line() {
    for trigger in [
        "plugin: { trigger: Comments.Added }",
        "plugin: { trigger: nodot }",
        "plugin: { }",
        "plugin: { trigger: comments.added, extra: 1 }",
        "plugin: { trigger: comments.added, where: \"1 +\" }",
        "plugin: { trigger: comments.added, where: \"event.x ==\" }",
    ] {
        let error = parse_definition(&workflow(trigger, RUN)).expect_err(trigger);
        assert!(error.line.is_some(), "{trigger}: {error}");
    }
}

#[test]
fn an_unknown_trigger_is_a_definition_problem_naming_it() {
    let definition = parse_definition(&workflow("plugin: { trigger: tasks.done }", RUN)).unwrap();
    let problem = check_plugins(&definition, &registry(), &actions()).unwrap_err();
    assert!(
        problem.contains("unknown plugin trigger `tasks.done`"),
        "{problem}"
    );
}

#[test]
fn a_plugin_action_parses_and_an_unregistered_one_is_unknown() {
    let definition = parse_definition(&workflow(
        "manual",
        "    plugin-action: { action: comments.archive, input: { id: \"${{ event.payload.commentId }}\" } }\n",
    ))
    .unwrap();
    assert_eq!(definition.actions[0].kind(), "plugin-action");
    let problem = check_plugins(&definition, &registry(), &actions()).unwrap_err();
    assert!(
        problem.contains("unknown plugin action `comments.archive`"),
        "{problem}"
    );
}

#[test]
fn a_step_has_exactly_one_kind_and_templates_must_parse() {
    for action in [
        "    run: ls\n    plugin-action: { action: a.b }\n",
        "    uses: delay\n    with: { duration: 1s }\n    plugin-action: { action: a.b }\n",
        "    plugin-action: { action: nodot }\n",
        "    plugin-action: { action: a.b, extra: 1 }\n",
        "    plugin-action: { action: a.b, input: { x: \"${{ \" } }\n",
        "    plugin-action: { action: a.b }\n    with: { x: 1 }\n",
    ] {
        assert!(
            parse_definition(&workflow("manual", action)).is_err(),
            "{action}"
        );
    }
}

#[test]
fn plugin_action_text_is_part_of_the_approved_fingerprint_and_others_are_unchanged() {
    let a = parse_definition(&workflow(
        "manual",
        "    plugin-action: { action: a.b, input: { x: 1 } }\n",
    ))
    .unwrap();
    let b = parse_definition(&workflow(
        "manual",
        "    plugin-action: { action: a.b, input: { x: 2 } }\n",
    ))
    .unwrap();
    let c = parse_definition(&workflow(
        "manual",
        "    plugin-action: { action: a.c, input: { x: 1 } }\n",
    ))
    .unwrap();
    assert_ne!(a.fingerprint(), b.fingerprint());
    assert_ne!(a.fingerprint(), c.fingerprint());
    // Triggers are not executable text, so adding one never withdraws approval.
    let plain = parse_definition(&workflow("manual", RUN)).unwrap();
    let with_plugin =
        parse_definition(&workflow("plugin: { trigger: comments.added }", RUN)).unwrap();
    assert_eq!(plain.fingerprint(), with_plugin.fingerprint());
}

#[test]
fn the_typed_uses_step_shape_is_accepted_then_refused_as_unknown() {
    let step = "    uses: plugin-action\n    with:\n      action: comments.notify\n      input: { text: \"${{ event.payload.commentId }}\" }\n";
    let definition = parse_definition(&workflow("manual", step)).unwrap();
    assert_eq!(definition.actions[0].kind(), "plugin-action");
    let problem = check_plugins(&definition, &registry(), &actions()).unwrap_err();
    assert!(
        problem.contains("unknown plugin action `comments.notify`"),
        "{problem}"
    );
    for bad in [
        "    uses: plugin-action\n    with: { action: nodot }\n",
        "    uses: plugin-action\n    with: { action: a.b, input: 3 }\n",
        "    uses: plugin-action\n    with: { action: a.b, extra: 1 }\n",
    ] {
        assert!(parse_definition(&workflow("manual", bad)).is_err(), "{bad}");
    }
}

#[test]
fn a_registered_action_with_valid_literal_and_templated_inputs_is_accepted() {
    for step in [
        "    plugin-action: { action: comments.resolve, input: { id: abc } }\n",
        "    plugin-action: { action: comments.resolve, input: { id: abc, priority: 2, urgent: true } }\n",
        // A templated value is checked when the step runs, whatever it names.
        "    plugin-action: { action: comments.resolve, input: { id: \"${{ event.payload.x }}\", priority: \"${{ event.payload.p }}\" } }\n",
        "    uses: plugin-action\n    with:\n      action: comments.resolve\n      input: { id: abc }\n",
    ] {
        let definition = parse_definition(&workflow("manual", step)).unwrap();
        check_plugins(&definition, &registry(), &actions())
            .unwrap_or_else(|p| panic!("{step}: {p}"));
    }
}

#[test]
fn literal_input_problems_name_the_step_and_the_action() {
    let cases = [
        (
            "    plugin-action: { action: comments.resolve, input: { id: a, nope: 1 } }\n",
            "unknown input `nope`",
        ),
        (
            "    plugin-action: { action: comments.resolve }\n",
            "needs the input `id`",
        ),
        (
            "    plugin-action: { action: comments.resolve, input: { id: a, priority: high } }\n",
            "input `priority` of plugin action `comments.resolve` must be a number",
        ),
        (
            "    uses: plugin-action\n    with:\n      action: comments.resolve\n      input: { id: 7 }\n",
            "input `id` of plugin action `comments.resolve` must be a string",
        ),
        (
            "    plugin-action: { action: comments.resolve, input: { id: a, urgent: \"yes\" } }\n",
            "must be a boolean",
        ),
    ];
    for (step, needle) in cases {
        let problem = problem_of(step);
        assert!(problem.starts_with("action `a`: "), "{problem}");
        assert!(problem.contains(needle), "{step}: {problem}");
    }
}

#[test]
fn a_refused_action_reports_its_reason() {
    let declaration: ActionDeclaration = serde_json::from_value(json!({
        "plugin_id": "lapis-comments", "id": "comments.resolve", "operation": "missing-op",
        "title": "Resolve", "input": {}
    }))
    .unwrap();
    let refused = ActionRegistry::build(vec![declaration], Some(&Catalog));
    let definition = parse_definition(&workflow(
        "manual",
        "    plugin-action: { action: comments.resolve }\n",
    ))
    .unwrap();
    let problem = check_plugins(&definition, &registry(), &refused).unwrap_err();
    assert!(
        problem.contains("action `a`: plugin action `comments.resolve` was refused")
            && problem.contains("lapis-comments.missing-op"),
        "{problem}"
    );
}

#[test]
fn the_resolved_operation_is_part_of_the_approved_fingerprint() {
    let definition = parse_definition(&workflow(
        "manual",
        "    plugin-action: { action: comments.resolve, input: { id: a } }\n",
    ))
    .unwrap();
    let binding = |version: &str| {
        let version = version.to_string();
        move |id: &str| (id == "comments.resolve").then(|| version.clone())
    };
    let v3 = definition.fingerprint_with(&binding("lapis-comments.resolve-comment@3:write"));
    assert_ne!(v3, definition.fingerprint());
    assert_ne!(
        v3,
        definition.fingerprint_with(&binding("lapis-comments.resolve-comment@4:write"))
    );
    assert_ne!(
        v3,
        definition.fingerprint_with(&binding("lapis-comments.resolve-comment@3:read"))
    );
    assert_eq!(
        v3,
        definition.fingerprint_with(&binding("lapis-comments.resolve-comment@3:write"))
    );
    // A step that names no plugin action is unaffected by any binding.
    let plain = parse_definition(&workflow("manual", RUN)).unwrap();
    assert_eq!(
        plain.fingerprint(),
        plain.fingerprint_with(&|_| Some("x".into()))
    );
}
