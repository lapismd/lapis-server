#![cfg(unix)]
mod common;

use std::sync::Arc;
use std::time::{Duration, Instant};

use common::definition;
use lapis_workflow_core::definition::Definition;
use lapis_workflow_core::engine::{Engine, RunContext};
use lapis_workflow_core::executor::{CancelToken, ExecutorRegistry};
use lapis_workflow_core::run::{MemoryRunStore, RunStatus, RunStore, TriggerEvent};

fn context(dir: &tempfile::TempDir, def: &Definition, cancel: CancelToken) -> RunContext {
    RunContext {
        vault_root: dir.path().to_path_buf(),
        trusted: true,
        approved_fingerprint: Some(def.fingerprint()),
        secrets: vec![],
        cancel,
        event: TriggerEvent::manual(),
    }
}

fn engine() -> (Engine, Arc<MemoryRunStore>) {
    let store = Arc::new(MemoryRunStore::default());
    (
        Engine::new(ExecutorRegistry::with_defaults(), store.clone()),
        store,
    )
}

#[tokio::test]
async fn waits_then_lets_the_next_action_run() {
    let dir = tempfile::tempdir().unwrap();
    let def = definition(
        "  - id: wait\n    uses: delay\n    with: { duration: 200ms }\n  - id: after\n    run: touch after\n",
    );
    let (engine, store) = engine();
    let started = Instant::now();
    let id = engine
        .run(&def, context(&dir, &def, CancelToken::default()))
        .await;
    assert!(started.elapsed() >= Duration::from_millis(200));
    assert_eq!(store.get(&id).unwrap().status, RunStatus::Completed);
    assert!(dir.path().join("after").exists());
}

#[tokio::test]
async fn cancelling_mid_wait_ends_promptly_and_runs_nothing_later() {
    let dir = tempfile::tempdir().unwrap();
    let def = definition(
        "  - id: wait\n    uses: delay\n    with: { duration: 1h }\n  - id: after\n    run: touch after\n",
    );
    let (engine, store) = engine();
    let cancel = CancelToken::default();
    let trigger = cancel.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(50)).await;
        trigger.cancel();
    });
    let started = Instant::now();
    let id = engine.run(&def, context(&dir, &def, cancel)).await;
    assert!(started.elapsed() < Duration::from_secs(5));
    assert_eq!(store.get(&id).unwrap().status, RunStatus::Cancelled);
    assert!(!dir.path().join("after").exists());
}

#[tokio::test]
async fn a_templated_duration_over_the_cap_fails_at_run_time() {
    let dir = tempfile::tempdir().unwrap();
    let def =
        definition("  - id: wait\n    uses: delay\n    with: { duration: \"${{ event.d }}\" }\n");
    let (engine, store) = engine();
    let mut ctx = context(&dir, &def, CancelToken::default());
    ctx.event = TriggerEvent::with_payload("x", serde_json::json!({ "d": "2d" })).unwrap();
    let id = engine.run(&def, ctx).await;
    assert_eq!(store.get(&id).unwrap().status, RunStatus::Failed);
}
