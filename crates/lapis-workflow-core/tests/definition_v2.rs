use lapis_workflow_core::definition::{
    ParseError, QueryKind, Trigger, UsesValidators, parse_definition, parse_definition_with,
};

fn reject(source: &str) -> ParseError {
    parse_definition(source).expect_err("must be rejected")
}

fn with_trigger(trigger: &str) -> String {
    format!("name: x\non:\n  - {trigger}\nactions:\n  - id: a\n    run: ls\n")
}

fn with_action(action: &str) -> String {
    format!("name: x\non: [manual]\nactions:\n  - id: a\n{action}")
}

#[test]
fn parses_note_matches_events_and_own_write_options() {
    let def = parse_definition(&with_trigger(
        "note: { events: [create, rename], paths: [\"Inbox/**\"], tags: [todo], \
         matches: { sql: \"select 1\" }, debounce: 2s, include_own_writes: true }",
    ))
    .unwrap();
    let Trigger::Note(note) = &def.on[0] else {
        panic!("note trigger")
    };
    assert_eq!(note.events.len(), 2);
    assert!(note.include_own_writes);
    assert_eq!(
        note.matches.as_ref().unwrap().sql.as_deref(),
        Some("select 1")
    );
}

#[test]
fn rejects_unknown_events_and_ambiguous_matches() {
    assert!(
        reject(&with_trigger("note: { events: [touch] }"))
            .message
            .contains("touch")
    );
    let both = reject(&with_trigger(
        "note: { matches: { sql: \"select 1\", filters: { and: [] } } }",
    ));
    assert!(both.message.contains("not both"), "{}", both.message);
    let neither = reject(&with_trigger("note: { matches: {} }"));
    assert!(neither.message.contains("needs"), "{}", neither.message);
    assert!(
        reject(&with_trigger("note: { matches: { filters: { x: 1 } } }"))
            .line
            .is_some()
    );
}

#[test]
fn schedule_timezone_must_be_an_iana_zone() {
    parse_definition(&with_trigger(
        "schedule: { cron: \"0 9 * * *\", timezone: Europe/London }",
    ))
    .unwrap();
    let error = reject(&with_trigger(
        "schedule: { cron: \"0 9 * * *\", timezone: Mars/Base }",
    ));
    assert!(error.message.contains("IANA"), "{}", error.message);
    assert_eq!(error.line, Some(3));
}

#[test]
fn metadata_query_takes_filters_or_sql_and_accepts_the_bases_alias() {
    for spelling in ["metadata", "bases"] {
        let def = parse_definition(&with_trigger(&format!(
            "query: {{ type: {spelling}, filters: {{ and: [] }} }}"
        )))
        .unwrap();
        let Trigger::Query(query) = &def.on[0] else {
            panic!("query trigger")
        };
        assert_eq!(query.kind, QueryKind::Metadata);
    }
    parse_definition(&with_trigger(
        "query: { type: metadata, sql: \"select 1\" }",
    ))
    .unwrap();
    assert!(
        reject(&with_trigger("query: { type: metadata }"))
            .message
            .contains("needs")
    );
    let both = "query: { type: metadata, sql: \"select 1\", filters: { and: [] } }";
    assert!(reject(&with_trigger(both)).message.contains("not both"));
    assert!(
        reject(&with_trigger("query: { type: tasks, sql: \"select 1\" }"))
            .message
            .contains("metadata")
    );
}

#[test]
fn uses_kinds_are_validated_and_unknown_kinds_rejected() {
    let ok = "    uses: delay\n    with: { duration: 30s }\n";
    parse_definition(&with_action(ok)).unwrap();
    let unknown = reject(&with_action("    uses: teleport\n    with: {}\n"));
    assert!(unknown.message.contains("teleport"));
    assert_eq!(unknown.line, Some(4));
    let mut validators = UsesValidators::default();
    validators.register("teleport", |_| Ok(()));
    parse_definition_with(&with_action("    uses: teleport\n"), &validators).unwrap();
}

#[test]
fn delay_duration_must_be_positive_and_within_a_day() {
    for bad in ["0", "0s", "-5s", "2d", "25h", "soon"] {
        let action = format!("    uses: delay\n    with: {{ duration: \"{bad}\" }}\n");
        assert!(parse_definition(&with_action(&action)).is_err(), "{bad}");
    }
    let day = "    uses: delay\n    with: { duration: 24h }\n";
    parse_definition(&with_action(day)).unwrap();
}

#[test]
fn other_builtin_kinds_check_their_with_maps() {
    let hook = "    uses: webhook\n    with: { url: \"https://x.test/\", expect: [200, 204] }\n";
    parse_definition(&with_action(hook)).unwrap();
    assert!(
        parse_definition(&with_action(
            "    uses: webhook\n    with: { method: GET }\n"
        ))
        .is_err()
    );
    let bad_status = "    uses: webhook\n    with: { url: \"https://x.test/\", expect: 42 }\n";
    assert!(parse_definition(&with_action(bad_status)).is_err());
    let meta = "    uses: set-metadata\n    with: { set: { status: done }, remove: [old] }\n";
    parse_definition(&with_action(meta)).unwrap();
    assert!(parse_definition(&with_action("    uses: set-metadata\n    with: {}\n")).is_err());
    let command = "    uses: command\n    with: { run: echo hi }\n";
    parse_definition(&with_action(command)).unwrap();
    assert!(parse_definition(&with_action("    run: ls\n    with: { a: 1 }\n")).is_err());
}

#[test]
fn uses_with_and_when_change_the_fingerprint_but_key_order_does_not() {
    let base = |with: &str, when: &str| {
        let source = format!(
            "name: x\non: [manual]\n{when}actions:\n  - id: a\n    uses: set-metadata\n    with: {with}\n"
        );
        parse_definition(&source).unwrap().fingerprint()
    };
    let one = base("{ set: { a: 1, b: 2 } }", "");
    assert_eq!(one, base("{ set: { b: 2, a: 1 } }", ""));
    assert_ne!(one, base("{ set: { a: 1, b: 3 } }", ""));
    assert_ne!(
        one,
        base("{ set: { a: 1, b: 2 } }", "when: [\"event.x == 1\"]\n")
    );
    assert_ne!(
        base("{ set: { a: 1 } }", "when: [\"event.a\"]\n"),
        base("{ set: { a: 1 } }", "when: [\"event.b\"]\n")
    );
}
