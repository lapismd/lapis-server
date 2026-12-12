//! SRV-WFL-028: declaration validation, ownership, duplicates and the sidecar glob.
use lapis_workflow_core::plugin::{
    MAX_PLUGIN_TRIGGERS, Registry, SourceGlob, TriggerDeclaration, validate,
};
use serde_json::{Value, json};

fn declaration(plugin: &str, id: &str) -> Value {
    json!({
        "plugin_id": plugin, "id": id, "title": "Comment added",
        "source": { "glob": format!(".lapis/{}/*.json", id.split('.').next().unwrap()) },
        "rule": { "kind": "array-item-added", "path": "comments[]", "key": "id" },
        "payload": {
            "threadId": { "from": "$doc.threadId", "type": "string" },
            "commentId": { "from": "$item.id", "type": "string" }
        }
    })
}

fn parse(value: Value) -> TriggerDeclaration {
    serde_json::from_value(value).expect("declaration parses")
}

fn refused(mut value: Value, edit: impl FnOnce(&mut Value)) -> String {
    edit(&mut value);
    validate(&parse(value)).expect_err("must be refused")
}

#[test]
fn a_comments_style_declaration_is_accepted_under_either_namespace() {
    validate(&parse(declaration("lapis-comments", "comments.added"))).unwrap();
    validate(&parse(declaration(
        "lapis-comments",
        "lapis-comments.added",
    )))
    .unwrap();
    let mut other = declaration("lapis-comments", "lapis-comments.added");
    other["source"]["glob"] = json!(".lapis/comments/*.json");
    assert!(
        validate(&parse(other))
            .unwrap_err()
            .contains("lapis-comments"),
        "the glob follows the id's namespace"
    );
    validate(&parse(declaration("tasks", "tasks.done"))).unwrap();
}

#[test]
fn an_id_must_be_owned_lowercase_and_a_namespace_plus_a_name() {
    let base = declaration("lapis-comments", "comments.added");
    for id in [
        "tasks.added",
        "comments",
        "comments.Added",
        "Comments.added",
        "a.b.c",
        ".x",
    ] {
        let reason = refused(base.clone(), |v| v["id"] = json!(id));
        assert!(
            reason.contains("`id`") || reason.contains("namespace"),
            "{id}: {reason}"
        );
    }
}

#[test]
fn unknown_keys_and_malformed_rules_are_rejected() {
    let mut extra = declaration("lapis-comments", "comments.added");
    extra["code"] = json!("alert(1)");
    assert!(serde_json::from_value::<TriggerDeclaration>(extra).is_err());
    let mut rule = declaration("lapis-comments", "comments.added");
    rule["rule"]["extra"] = json!(1);
    assert!(serde_json::from_value::<TriggerDeclaration>(rule).is_err());
    let mut kind = declaration("lapis-comments", "comments.added");
    kind["rule"]["kind"] = json!("array-item-moved");
    assert!(serde_json::from_value::<TriggerDeclaration>(kind).is_err());
    let mut listed = declaration("lapis-comments", "comments.added");
    listed["rule"] = json!({"kind":"field-changed","path":"c[]","key":"id","field":"x","to":[1]});
    assert!(serde_json::from_value::<TriggerDeclaration>(listed).is_err());
    let base = declaration("lapis-comments", "comments.added");
    for path in ["comments", "comments[0]", "a b[]", "[]x"] {
        let reason = refused(base.clone(), |v| v["rule"]["path"] = json!(path));
        assert!(reason.contains("rule.path"), "{path}: {reason}");
    }
    let reason = refused(base, |v| v["rule"]["key"] = json!("a.b"));
    assert!(reason.contains("rule.key"));
}

#[test]
fn payload_names_and_sources_are_checked() {
    let base = declaration("lapis-comments", "comments.added");
    for (name, from) in [
        ("Thread", "$doc.x"),
        ("thread_id", "$doc.x"),
        ("a", "$env.HOME"),
        ("a", "$file.dir"),
        ("a", "$item."),
        ("a", "$doc.a..b"),
        ("a", "item.id"),
    ] {
        let reason = refused(base.clone(), |v| {
            v["payload"] = json!({ name: { "from": from, "type": "string" } });
        });
        assert!(reason.contains("payload"), "{name} {from}: {reason}");
    }
    let many: serde_json::Map<String, Value> = (0..17)
        .map(|n| {
            (
                format!(
                    "f{}",
                    [
                        "a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l", "m", "n", "o",
                        "p", "q"
                    ][n]
                ),
                json!({"from":"$doc.x","type":"string"}),
            )
        })
        .collect();
    let reason = refused(base, |v| v["payload"] = Value::Object(many));
    assert!(reason.contains("more than 16"), "{reason}");
}

#[test]
fn the_glob_is_vault_relative_json_and_hides_nothing_but_the_plugins_own_folder() {
    for glob in [
        "/etc/*.json",
        "../x/*.json",
        "a/../b.json",
        "a\\b.json",
        "c:/a.json",
        "notes/*.md",
        "notes/**",
        ".git/config.json",
        ".lapis/other/*.json",
        ".lapis/*.json",
        ".hidden/*.json",
        "a/.b/*.json",
        ".lapis/comments/.secret/x.json",
        "{a/b,c}.json",
        "a//b.json",
    ] {
        assert!(
            SourceGlob::new(glob, "comments").is_err(),
            "{glob} must be refused"
        );
    }
    assert!(SourceGlob::new(&"a/".repeat(130), "comments").is_err());
    for glob in [
        ".lapis/comments/*.json",
        ".lapis/comments/**/*.json",
        "data/**/*.json",
        "*.json",
    ] {
        SourceGlob::new(glob, "comments").unwrap();
    }
}

#[test]
fn a_wildcard_never_reaches_a_hidden_path() {
    let any = SourceGlob::new("**/*.json", "comments").unwrap();
    assert!(any.is_match("a/b.json"));
    for path in [
        ".git/x.json",
        "a/.cache/x.json",
        ".lapis/app.json",
        ".lapis/other/x.json",
    ] {
        assert!(!any.is_match(path), "{path}");
    }
    assert!(
        any.is_match(".lapis/comments/x.json"),
        "the plugin's own folder is visible to it"
    );
    assert!(!any.is_match(".lapis/comments/.tmp/x.json"));
    let own = SourceGlob::new(".lapis/comments/*.json", "comments").unwrap();
    assert_eq!(own.prefix(), ".lapis/comments");
    assert!(own.is_match(".lapis/comments/n1.json"));
    assert!(
        !own.is_match(".lapis/comments/sub/n1.json"),
        "`*` does not cross `/`"
    );
    let braces = SourceGlob::new("{.git,data}/x.json", "comments").unwrap();
    assert!(braces.is_match("data/x.json") && !braces.is_match(".git/x.json"));
}

#[test]
fn duplicate_ids_across_plugins_are_refused_and_both_reported() {
    let registry = Registry::build(vec![
        parse(declaration("lapis-comments", "comments.added")),
        parse(declaration("comments", "comments.added")),
        parse(declaration("tasks", "tasks.done")),
    ]);
    assert!(registry.get("comments.added").is_none());
    assert!(registry.get("tasks.done").is_some());
    let reason = registry.refused().get("comments.added").unwrap();
    assert!(
        reason.contains("`lapis-comments`") && reason.contains("`comments`"),
        "{reason}"
    );
    let problem = registry.problem("comments.added").unwrap();
    assert!(problem.contains("refused"), "{problem}");
    assert!(
        registry
            .problem("nope.x")
            .unwrap()
            .contains("unknown plugin trigger")
    );
}

#[test]
fn a_plugin_may_declare_at_most_sixteen_and_the_rest_are_refused() {
    let names: Vec<String> = (0..=MAX_PLUGIN_TRIGGERS)
        .map(|n| format!("t{}", "abcdefghijklmnopqrstuvwxyz".chars().nth(n).unwrap()))
        .collect();
    let registry = Registry::build(
        names
            .iter()
            .map(|name| parse(declaration("tasks", &format!("tasks.{name}"))))
            .collect(),
    );
    assert_eq!(registry.accepted().count(), MAX_PLUGIN_TRIGGERS);
    assert_eq!(registry.refused().len(), 1);
}

#[test]
fn a_malformed_declaration_does_not_disturb_the_others() {
    let mut bad = declaration("lapis-comments", "comments.bad");
    bad["source"]["glob"] = json!("../outside.json");
    let registry = Registry::build(vec![
        parse(bad),
        parse(declaration("lapis-comments", "comments.added")),
    ]);
    assert!(registry.get("comments.added").is_some());
    assert!(
        registry
            .problem("comments.bad")
            .unwrap()
            .contains("refused")
    );
}
