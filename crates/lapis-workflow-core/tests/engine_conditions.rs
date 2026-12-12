#![cfg(unix)]
mod common;

use std::sync::Arc;

use lapis_workflow_core::definition::{Definition, parse_definition};
use lapis_workflow_core::engine::{Engine, RunContext};
use lapis_workflow_core::executor::{CancelToken, ExecutorRegistry};
use lapis_workflow_core::expr::Limits;
use lapis_workflow_core::run::{
    EvidenceData, MemoryRunStore, RunStatus, RunStore, StepStatus, TriggerEvent,
};
use serde_json::json;

fn engine() -> (Engine, Arc<MemoryRunStore>) {
    let store = Arc::new(MemoryRunStore::default());
    (
        Engine::new(ExecutorRegistry::with_command(), store.clone()),
        store,
    )
}

fn context(dir: &tempfile::TempDir, def: &Definition, event: TriggerEvent) -> RunContext {
    RunContext {
        vault_root: dir.path().to_path_buf(),
        trusted: true,
        approved_fingerprint: Some(def.fingerprint()),
        secrets: vec![],
        cancel: CancelToken::default(),
        event,
    }
}

fn note_event(path: &str) -> TriggerEvent {
    TriggerEvent::with_payload("note", json!({ "path": path, "count": 2 })).unwrap()
}

fn notes(store: &MemoryRunStore, id: &str) -> Vec<String> {
    store
        .evidence_after(id, 0, 100)
        .into_iter()
        .filter_map(|row| match row.data {
            EvidenceData::Note { text } => Some(text),
            _ => None,
        })
        .collect()
}

fn def(when: &str, run: &str) -> Definition {
    let source =
        format!("name: t\non: [manual]\nwhen:\n{when}actions:\n  - id: a\n    run: {run}\n");
    parse_definition(&source).unwrap()
}

#[tokio::test]
async fn all_conditions_must_hold_and_a_false_one_skips_with_a_reason() {
    let dir = tempfile::tempdir().unwrap();
    let (engine, store) = engine();
    let ok = def(
        "  - \"event.count >= 2\"\n  - \"event.path.endsWith('.md')\"\n",
        "touch ran",
    );
    let id = engine
        .run(&ok, context(&dir, &ok, note_event("a.md")))
        .await;
    assert_eq!(store.get(&id).unwrap().status, RunStatus::Completed);
    assert!(dir.path().join("ran").exists());

    let id = engine
        .run(&ok, context(&dir, &ok, note_event("a.txt")))
        .await;
    assert_eq!(store.get(&id).unwrap().status, RunStatus::Skipped);
    assert!(notes(&store, &id)[0].contains("condition not met"));
}

#[tokio::test]
async fn unknown_data_is_a_failed_run_not_a_silent_false() {
    let dir = tempfile::tempdir().unwrap();
    let (engine, store) = engine();
    let bad = def("  - \"event.path < 3\"\n", "touch ran");
    let id = engine
        .run(&bad, context(&dir, &bad, note_event("a.md")))
        .await;
    assert_eq!(store.get(&id).unwrap().status, RunStatus::Failed);
    assert!(!dir.path().join("ran").exists());
}

#[tokio::test]
async fn an_over_budget_condition_skips_with_a_limit_reason() {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(MemoryRunStore::default());
    let limits = Limits {
        max_steps: 3,
        ..Limits::default()
    };
    let engine = Engine::new(ExecutorRegistry::with_command(), store.clone()).with_limits(limits);
    let heavy = def("  - \"1 in [1, 2, 3, 4, 5, 6]\"\n", "touch ran");
    let id = engine
        .run(&heavy, context(&dir, &heavy, note_event("a.md")))
        .await;
    assert_eq!(store.get(&id).unwrap().status, RunStatus::Skipped);
    assert!(notes(&store, &id)[0].contains("limit"));
    assert!(!dir.path().join("ran").exists());
}

#[tokio::test]
async fn a_path_cannot_inject_a_command_through_run() {
    let dir = tempfile::tempdir().unwrap();
    let (engine, store) = engine();
    let hostile = "a'; touch pwned; '.md";
    let run = "\"printf %s ${{ event.path }} > out.txt\"";
    let d = def("", run);
    let id = engine.run(&d, context(&dir, &d, note_event(hostile))).await;
    assert_eq!(store.get(&id).unwrap().status, RunStatus::Completed);
    assert_eq!(
        std::fs::read_to_string(dir.path().join("out.txt")).unwrap(),
        hostile
    );
    assert!(!dir.path().join("pwned").exists());
}

#[tokio::test]
async fn event_values_are_exported_as_environment_variables() {
    let dir = tempfile::tempdir().unwrap();
    let (engine, store) = engine();
    let event = TriggerEvent::with_payload(
        "note",
        json!({ "path": "x y.md", "from": { "path": "old.md" } }),
    )
    .unwrap();
    let d = def(
        "",
        "\"printf '%s|%s|%s' \\\"$LAPIS_EVENT_PATH\\\" \\\"$LAPIS_EVENT_FROM_PATH\\\" $LAPIS_EVENT_KIND\"",
    );
    let id = engine.run(&d, context(&dir, &d, event)).await;
    let logs: String = store
        .evidence_after(&id, 0, 100)
        .into_iter()
        .filter_map(|row| match row.data {
            EvidenceData::Log { text, .. } => Some(text),
            _ => None,
        })
        .collect();
    assert_eq!(logs, "x y.md|old.md|note");
}

#[test]
fn template_syntax_errors_and_unknown_roots_are_rejected_at_parse() {
    let bad = "name: t\non: [manual]\nactions:\n  - id: a\n    run: echo ${{ secrets.token }}\n";
    let error = parse_definition(bad).unwrap_err();
    assert!(error.message.contains("secrets"), "{}", error.message);
    assert_eq!(error.line, Some(4));
    assert!(
        parse_definition(
            "name: t\non: [manual]\nwhen: [\"event.\"]\nactions:\n  - id: a\n    run: ls\n"
        )
        .is_err()
    );
}

#[tokio::test]
async fn a_failing_render_stops_the_action_and_the_run() {
    let dir = tempfile::tempdir().unwrap();
    let (engine, store) = engine();
    let d = def("", "\"touch ran; echo ${{ event.path < 3 }}\"");
    let id = engine.run(&d, context(&dir, &d, note_event("a.md"))).await;
    assert_eq!(store.get(&id).unwrap().status, RunStatus::Failed);
    assert!(!dir.path().join("ran").exists());
    let rows = store.evidence_after(&id, 0, 20);
    assert!(rows.iter().any(|r| matches!(&r.data,
        EvidenceData::Step { status: StepStatus::Failed, output: Some(m), .. } if m.contains("template failed"))));
}

#[test]
fn the_fingerprint_hashes_template_text_for_every_event() {
    let d = def("", "\"echo ${{ event.path }}\"");
    let again = def("", "\"echo ${{ event.path }}\"");
    assert_eq!(d.fingerprint(), again.fingerprint());
    assert_ne!(
        d.fingerprint(),
        def("", "\"echo ${{ event.count }}\"").fingerprint()
    );
}

#[tokio::test]
async fn a_run_beyond_the_chain_depth_limit_is_skipped_with_a_reason() {
    use lapis_workflow_core::run::MAX_CHAIN_DEPTH;
    let dir = tempfile::tempdir().unwrap();
    let (engine, store) = engine();
    let d = def("", "touch ran");
    let event = note_event("a.md").with_chain_depth(MAX_CHAIN_DEPTH + 1);
    let id = engine.run(&d, context(&dir, &d, event)).await;
    assert_eq!(store.get(&id).unwrap().status, RunStatus::Skipped);
    assert!(notes(&store, &id)[0].contains("too deep"));
}
