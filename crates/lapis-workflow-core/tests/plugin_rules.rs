//! SRV-WFL-029 and SRV-WFL-030: the closed difference rules and typed payloads.
use lapis_workflow_core::plugin::{MAX_OCCURRENCES, Rule, TriggerDeclaration, build_payload, diff};
use serde_json::{Value, json};

fn rule(value: Value) -> Rule {
    serde_json::from_value(value).unwrap()
}

fn added() -> Rule {
    rule(json!({"kind":"array-item-added","path":"comments[]","key":"id"}))
}

fn removed() -> Rule {
    rule(json!({"kind":"array-item-removed","path":"comments[]","key":"id"}))
}

fn changed(extra: Value) -> Rule {
    let mut base =
        json!({"kind":"field-changed","path":"comments[]","key":"id","field":"resolved"});
    base.as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    rule(base)
}

fn ids(items: &[Value]) -> Vec<String> {
    items.iter().map(|item| item["id"].to_string()).collect()
}

#[test]
fn added_raises_one_per_new_key_and_an_absent_baseline_is_empty() {
    let before = json!({"comments":[{"id":"a"},{"id":"b"}]});
    let now = json!({"comments":[{"id":"a"},{"id":"b"},{"id":"c"},{"id":"d"}]});
    assert_eq!(
        ids(&diff(&added(), Some(&before), &now).occurrences),
        ["\"c\"", "\"d\""]
    );
    assert_eq!(diff(&added(), None, &now).occurrences.len(), 4);
    assert!(diff(&added(), Some(&now), &now).occurrences.is_empty());
    assert!(
        diff(&added(), Some(&now), &json!({}))
            .occurrences
            .is_empty(),
        "a missing array is empty"
    );
}

#[test]
fn removed_uses_the_previous_item() {
    let before = json!({"comments":[{"id":"a","text":"old"},{"id":"b"}]});
    let now = json!({"comments":[{"id":"b"}]});
    let found = diff(&removed(), Some(&before), &now);
    assert_eq!(found.occurrences, [json!({"id":"a","text":"old"})]);
    assert!(diff(&removed(), None, &now).occurrences.is_empty());
}

#[test]
fn field_changed_needs_the_key_in_both_and_honours_from_and_to() {
    let before =
        json!({"comments":[{"id":"a","resolved":false},{"id":"b","resolved":true},{"id":"c"}]});
    let now = json!({"comments":[{"id":"a","resolved":true},{"id":"b","resolved":true},{"id":"c","resolved":true},{"id":"d","resolved":true}]});
    // c gained the field (absent reads as null); d is new and so is not a change.
    assert_eq!(
        ids(&diff(&changed(json!({})), Some(&before), &now).occurrences),
        ["\"a\"", "\"c\""]
    );
    assert_eq!(
        ids(&diff(&changed(json!({"to":true})), Some(&before), &now).occurrences),
        ["\"a\"", "\"c\""]
    );
    assert_eq!(
        ids(&diff(
            &changed(json!({"from":false,"to":true})),
            Some(&before),
            &now
        )
        .occurrences),
        ["\"a\""]
    );
    assert_eq!(
        ids(&diff(&changed(json!({"from":null})), Some(&before), &now).occurrences),
        ["\"c\""]
    );
    assert!(
        diff(&changed(json!({"to":false})), Some(&before), &now)
            .occurrences
            .is_empty()
    );
    assert!(diff(&changed(json!({})), None, &now).occurrences.is_empty());
}

#[test]
fn nested_paths_and_numeric_keys_work() {
    let nested = rule(json!({"kind":"array-item-added","path":"data.threads[]","key":"n"}));
    let found = diff(
        &nested,
        Some(&json!({"data":{"threads":[{"n":1}]}})),
        &json!({"data":{"threads":[{"n":1},{"n":2}]}}),
    );
    assert_eq!(found.occurrences, [json!({"n":2})]);
    let top = rule(json!({"kind":"array-item-added","path":"[]","key":"id"}));
    assert_eq!(
        diff(
            &top,
            Some(&json!([{"id":"a"}])),
            &json!([{"id":"a"},{"id":"b"}])
        )
        .occurrences
        .len(),
        1
    );
}

#[test]
fn items_without_a_scalar_key_and_duplicate_keys_are_skipped_and_reported() {
    let now = json!({"comments":[{"id":"a"},{"text":"no key"},{"id":{"x":1}},{"id":"b"},{"id":"b"},null]});
    let found = diff(&added(), Some(&json!({})), &now);
    assert_eq!(ids(&found.occurrences), ["\"a\""]);
    assert_eq!(found.errors.len(), 4, "{:?}", found.errors);
    assert!(found.errors.iter().any(|e| e.contains("duplicate")));
    let wrong = diff(&added(), None, &json!({"comments": {"id": "a"}}));
    assert!(wrong.occurrences.is_empty() && wrong.errors[0].contains("not an array"));
}

#[test]
fn one_change_raises_a_bounded_number_of_occurrences() {
    let items: Vec<Value> = (0..50).map(|n| json!({"id": n})).collect();
    let found = diff(&added(), None, &json!({"comments": items}));
    assert_eq!(found.occurrences.len(), MAX_OCCURRENCES);
    assert!(found.errors.iter().any(|e| e.contains("dropped")));
}

fn declaration(payload: Value) -> TriggerDeclaration {
    serde_json::from_value(json!({
        "plugin_id": "lapis-comments", "id": "comments.added", "title": "t",
        "source": {"glob": ".lapis/comments/*.json"},
        "rule": {"kind":"array-item-added","path":"comments[]","key":"id"},
        "payload": payload
    }))
    .unwrap()
}

#[test]
fn payloads_copy_typed_values_from_item_doc_and_file() {
    let declaration = declaration(json!({
        "commentId": {"from":"$item.id","type":"string"},
        "n": {"from":"$item.n","type":"number"},
        "flag": {"from":"$item.meta.flag","type":"boolean"},
        "notePath": {"from":"$doc.notePath","type":"string"},
        "file": {"from":"$file.path","type":"string"},
        "fileName": {"from":"$file.name","type":"string"}
    }));
    let item = json!({"id":"c1","n":"4.5","meta":{"flag":"true"}});
    let document = json!({"notePath":"Inbox/a.md"});
    let payload = build_payload(&declaration, &item, &document, ".lapis/comments/n1.json").unwrap();
    assert_eq!(
        Value::Object(payload),
        json!({"commentId":"c1","n":4.5,"flag":true,"notePath":"Inbox/a.md",
               "file":".lapis/comments/n1.json","fileName":"n1.json"})
    );
}

#[test]
fn an_absent_or_mistyped_value_drops_the_occurrence_with_a_reason() {
    let d = declaration(json!({"x": {"from":"$item.x","type":"number"}}));
    for item in [
        json!({}),
        json!({"x":null}),
        json!({"x":"abc"}),
        json!({"x":[1]}),
        json!({"x":{"a":1}}),
        json!({"x":true}),
    ] {
        let reason = build_payload(&d, &item, &json!({}), "f.json").expect_err("dropped");
        assert!(reason.contains("payload `x`"), "{item}: {reason}");
    }
    let b = declaration(json!({"x": {"from":"$item.x","type":"boolean"}}));
    assert!(build_payload(&b, &json!({"x":"yes"}), &json!({}), "f.json").is_err());
}

#[test]
fn hostile_text_is_data_and_long_text_is_bounded() {
    let d = declaration(json!({"t": {"from":"$item.t","type":"string"}}));
    let hostile = "${{ run.id }} $(touch pwned) `id` '; rm -rf / #\u{0}";
    let payload = build_payload(&d, &json!({"t": hostile}), &json!({}), "f.json").unwrap();
    assert_eq!(
        payload["t"], hostile,
        "stored byte for byte, never expanded"
    );
    let long = "é".repeat(5000);
    let payload = build_payload(&d, &json!({"t": long}), &json!({}), "f.json").unwrap();
    let cut = payload["t"].as_str().unwrap();
    assert!(cut.len() <= 2048 && cut.chars().all(|c| c == 'é'));
}
