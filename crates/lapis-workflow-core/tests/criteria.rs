use lapis_workflow_core::criteria::{Param, compile};
use serde_json::json;

fn sql(filters: serde_json::Value) -> (String, Vec<(String, Param)>) {
    let compiled = compile(&filters).expect("compiles");
    (compiled.sql, compiled.params)
}

#[test]
fn file_columns_compare_against_bound_parameters() {
    let (sql, params) = sql(json!({"and": [
        {"column": "file.name", "op": "=", "value": "x'; DROP TABLE files; --"},
        {"column": "file.size", "op": ">=", "value": 10},
        {"column": "file.mtime", "op": "<", "value": "2026-01-02"},
    ]}));
    assert!(sql.starts_with("SELECT n.path AS path FROM notes n WHERE (n.name = :p0 AND n.size >= :p1 AND n.mtime < :p2)"));
    assert!(
        !sql.contains("DROP"),
        "values are never interpolated: {sql}"
    );
    assert_eq!(params[0].1, Param::Text("x'; DROP TABLE files; --".into()));
    assert_eq!(params[1].1, Param::Real(10.0));
    assert_eq!(params[2].1, Param::Real(1_767_312_000_000.0));
}

#[test]
fn properties_pick_the_typed_column_and_negate_with_not_exists() {
    let (sql, params) = sql(json!({"or": [
        {"column": "status", "op": "=", "value": "open"},
        {"column": "note.Score", "op": ">", "value": 3},
        {"column": "due", "op": "<=", "value": "2026-10-24"},
        {"column": "done", "op": "!=", "value": true},
    ]}));
    assert!(sql.contains("p.name = :p1 AND p.text = :p0"));
    assert!(sql.contains("p.number > :p2"));
    assert!(sql.contains("p.date <= :p4"));
    assert!(sql.contains("NOT EXISTS (SELECT 1 FROM note_properties p WHERE p.path = n.path AND p.name = :p7 AND p.boolean = :p6)"));
    assert_eq!(params[3].1, Param::Text("score".into()));
}

#[test]
fn text_operators_escape_like_wildcards() {
    let (sql, params) = sql(json!({"and": [
        {"column": "file.name", "op": "contains", "value": "50%_off"},
        {"column": "title", "op": "startsWith", "value": "Re:"},
        {"column": "file.path", "op": "endsWith", "value": ".md"},
    ]}));
    assert!(sql.contains("n.name LIKE :p0 ESCAPE '\\'"));
    assert_eq!(params[0].1, Param::Text("%50\\%\\_off%".into()));
    assert!(sql.contains("p.text LIKE :p1 ESCAPE '\\'"));
    assert_eq!(params[3].1, Param::Text("%.md".into()));
    assert_eq!(params[1].1, Param::Text("Re:%".into()));
}

#[test]
fn tag_folder_link_and_property_predicates_use_the_views() {
    let (sql, params) = sql(json!({"and": [
        {"column": "file.tags", "op": "hasTag", "value": "#Work"},
        {"column": "file.folder", "op": "!inFolder", "value": "/Archive/"},
        {"column": "file.links", "op": "hasLink", "value": "[[Index]]"},
        {"column": "file.links", "op": "!hasLink", "value": "gone"},
        {"column": "x", "op": "hasProperty"},
        {"column": "file.name", "op": "!hasProperty", "value": "Owner"},
    ]}));
    assert!(sql.contains("note_tags t WHERE t.path = n.path AND t.tag = :p0"));
    assert_eq!(params[0].1, Param::Text("work".into()));
    assert!(
        sql.contains("NOT (n.folder = :p1 OR n.folder LIKE :p2 ESCAPE '\\')")
            || sql.contains("NOT ((n.folder = :p1")
    );
    assert_eq!(params[1].1, Param::Text("Archive".into()));
    assert!(sql.contains(
        "note_links l WHERE l.path = n.path AND (l.resolved_path = :p3 OR l.target = :p4)"
    ));
    assert!(sql.contains("p.name = :p7"));
    assert_eq!(
        params.last().map(|p| p.1.clone()),
        Some(Param::Text("owner".into()))
    );
}

#[test]
fn empty_checks_cover_files_tags_and_properties() {
    let (sql, _) = sql(json!({"and": [
        {"column": "file.folder", "op": "isEmpty"},
        {"column": "file.tags", "op": "!isEmpty"},
        {"column": "summary", "op": "isEmpty"},
    ]}));
    assert!(sql.contains("(n.folder IS NULL OR n.folder = '')"));
    assert!(
        sql.contains("NOT NOT EXISTS (SELECT 1 FROM note_tags") || sql.contains("NOT NOT EXISTS")
    );
    assert!(sql.contains("COALESCE(p.text, '') <> ''"));
}

#[test]
fn not_negates_the_disjunction_of_its_members() {
    let (sql, _) = sql(json!({"not": [
        {"column": "file.name", "op": "=", "value": "a"},
        {"column": "file.name", "op": "=", "value": "b"},
    ]}));
    assert!(sql.ends_with("NOT (n.name = :p0 OR n.name = :p1)"));
}

#[test]
fn formulas_and_malformed_filters_are_rejected_with_a_reason() {
    let formula = compile(&json!({"and": ["file.name.contains(\"a\")"]})).unwrap_err();
    assert!(formula.to_string().contains("is a formula"), "{formula}");
    let formula_column =
        compile(&json!({"and": [{"column": "formula.age", "op": "=", "value": 1}]})).unwrap_err();
    assert!(formula_column.to_string().contains("formula"));
    for bad in [
        json!({"and": []}),
        json!({"and": [], "or": []}),
        json!([]),
        json!({"and": [{"column": "x", "op": "matches", "value": "a"}]}),
        json!({"and": [{"column": "file.nope", "op": "=", "value": "a"}]}),
        json!({"and": [{"column": "file.size", "op": "=", "value": "big"}]}),
        json!({"and": [{"column": "x", "op": "=", "value": {"a": 1}}]}),
        json!({"and": [{"column": "x", "op": "=", "value": 1, "extra": 1}]}),
        json!({"and": [{"column": "file.tags", "op": "=", "value": "a"}]}),
        json!({"and": [{"column": "file.size", "op": "contains", "value": "1"}]}),
    ] {
        assert!(compile(&bad).is_err(), "{bad} should be rejected");
    }
}

#[test]
fn nesting_and_condition_counts_are_bounded() {
    let mut deep = json!({"and": [{"column": "x", "op": "=", "value": 1}]});
    for _ in 0..8 {
        deep = json!({"and": [deep]});
    }
    assert!(compile(&deep).is_err());
    let many: Vec<_> = (0..65)
        .map(|i| json!({"column": "x", "op": "=", "value": i}))
        .collect();
    assert!(compile(&json!({"or": many})).is_err());
}
