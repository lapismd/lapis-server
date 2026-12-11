use lapis_workflow_core::definition::{Trigger, parse_definition};

const FULL: &str = r#"
name: Everything
enabled: true
on:
  - manual
  - schedule: { cron: "0 9 * * 1-5" }
  - schedule: { every: 5m }
  - note: { events: [create, modify], paths: ["Inbox/**"], tags: [todo], debounce: 2s }
  - query: { type: tasks, view: overdue, mode: transition }
when:
  - "event.count >= 1"
concurrency: { group: g, policy: cancel-previous }
actions:
  - id: first
    run: echo hi
    cwd: scripts
    env: { A: b }
    timeout: 60s
    retry: { max: 2, backoff: 10s }
  - id: second
    uses: delay
    with: { duration: 5s }
"#;

#[test]
fn parses_every_trigger_kind_without_loss() {
    let def = parse_definition(FULL).expect("valid");
    assert_eq!(def.name, "Everything");
    assert_eq!(def.on.len(), 5);
    assert!(matches!(def.on[0], Trigger::Manual));
    assert!(matches!(def.on[3], Trigger::Note(_)));
    assert_eq!(def.actions[0].timeout().as_secs(), 60);
    assert_eq!(def.actions[0].retry.as_ref().unwrap().max, 2);
    assert_eq!(def.actions[1].kind(), "delay");
    assert_eq!(def.actions[0].kind(), "command");
}

fn reject(source: &str) -> lapis_workflow_core::definition::ParseError {
    parse_definition(source).expect_err("must be rejected")
}

#[test]
fn rejects_unknown_keys_with_a_position() {
    let error = reject("name: x\non: [manual]\nbogus: 1\nactions:\n  - id: a\n    run: ls\n");
    assert!(error.message.contains("bogus"), "{error}");
    assert_eq!(error.line, Some(3));
}

#[test]
fn rejects_duplicate_action_ids_at_the_second_use() {
    let error =
        reject("name: x\non: [manual]\nactions:\n  - id: a\n    run: ls\n  - id: a\n    run: ls\n");
    assert!(error.message.contains("duplicate action id `a`"), "{error}");
    assert_eq!(error.line, Some(6));
}

#[test]
fn rejects_empty_triggers_actions_and_bad_durations() {
    assert!(
        reject("name: x\non: []\nactions:\n  - id: a\n    run: ls\n")
            .message
            .contains("`on`")
    );
    assert!(
        reject("name: x\non: [manual]\nactions: []\n")
            .message
            .contains("`actions`")
    );
    let bad = "name: x\non: [manual]\nactions:\n  - id: a\n    run: ls\n    timeout: soon\n";
    assert!(reject(bad).message.contains("duration"));
}

#[test]
fn rejects_actions_without_exactly_one_executor_and_bad_schedules() {
    let both = "name: x\non: [manual]\nactions:\n  - id: a\n    run: ls\n    uses: z\n";
    assert!(
        reject(both)
            .message
            .contains("exactly one of `run` or `uses`")
    );
    let neither = "name: x\non: [manual]\nactions:\n  - id: a\n";
    assert!(
        reject(neither)
            .message
            .contains("exactly one of `run` or `uses`")
    );
    let sched = "name: x\non:\n  - schedule: {}\nactions:\n  - id: a\n    run: ls\n";
    assert!(reject(sched).message.contains("cron"));
}

#[test]
fn fingerprint_tracks_commands_but_not_comments_or_key_order() {
    let a = parse_definition("name: x\non: [manual]\nactions:\n  - id: a\n    run: ls\n").unwrap();
    let b = parse_definition(
        "# note\nactions:\n  - run: ls # same\n    id: a\nname: x\non: [manual]\n",
    )
    .unwrap();
    let c =
        parse_definition("name: x\non: [manual]\nactions:\n  - id: a\n    run: ls -l\n").unwrap();
    assert_eq!(a.fingerprint(), b.fingerprint());
    assert_ne!(a.fingerprint(), c.fingerprint());
}
