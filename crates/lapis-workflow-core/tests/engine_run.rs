#![cfg(unix)]
mod common;

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use common::definition;
use lapis_workflow_core::definition::Definition;
use lapis_workflow_core::engine::{Engine, RunContext};
use lapis_workflow_core::executor::{
    ActionContext, CancelToken, Executor, ExecutorRegistry, Outcome,
};
use lapis_workflow_core::run::{
    Evidence, EvidenceData, MemoryRunStore, RunStatus, RunStore, StepStatus, TriggerEvent,
};

fn engine() -> (Engine, Arc<MemoryRunStore>) {
    let store = Arc::new(MemoryRunStore::default());
    (
        Engine::new(ExecutorRegistry::with_command(), store.clone()),
        store,
    )
}

fn context(dir: &tempfile::TempDir, def: &Definition) -> RunContext {
    RunContext {
        vault_root: dir.path().to_path_buf(),
        trusted: true,
        approved_fingerprint: Some(def.fingerprint()),
        secrets: vec![],
        cancel: CancelToken::default(),
        event: TriggerEvent::manual(),
    }
}

fn steps(rows: &[Evidence]) -> Vec<(String, StepStatus)> {
    rows.iter()
        .filter_map(|row| match &row.data {
            EvidenceData::Step { step, status, .. } => Some((step.clone(), *status)),
            _ => None,
        })
        .collect()
}

#[tokio::test]
async fn runs_actions_in_order_with_a_monotonic_cursor() {
    let dir = tempfile::tempdir().unwrap();
    let def = definition("  - id: one\n    run: echo first\n  - id: two\n    run: echo second\n");
    let (engine, store) = engine();
    let id = engine.run(&def, context(&dir, &def)).await;
    assert_eq!(store.get(&id).unwrap().status, RunStatus::Completed);
    let rows = store.evidence_after(&id, 0, 100);
    assert!(rows.windows(2).all(|w| w[1].sequence == w[0].sequence + 1));
    assert_eq!(rows[0].sequence, 1);
    assert_eq!(
        steps(&rows),
        [
            ("one".into(), StepStatus::Running),
            ("one".into(), StepStatus::Completed),
            ("two".into(), StepStatus::Running),
            ("two".into(), StepStatus::Completed),
        ]
    );
    // Reading after a cursor yields each later row exactly once.
    let tail = store.evidence_after(&id, 2, 100);
    assert_eq!(tail.len(), rows.len() - 2);
    assert_eq!(tail[0].sequence, 3);
    assert!(store.evidence_after(&id, rows.len() as u64, 100).is_empty());
    assert_eq!(store.evidence_after(&id, 0, 3).len(), 3);
}

#[tokio::test]
async fn stops_at_the_first_failed_action() {
    let dir = tempfile::tempdir().unwrap();
    let def = definition("  - id: bad\n    run: exit 1\n  - id: later\n    run: touch ran\n");
    let (engine, store) = engine();
    let id = engine.run(&def, context(&dir, &def)).await;
    assert_eq!(store.get(&id).unwrap().status, RunStatus::Failed);
    assert!(!dir.path().join("ran").exists());
    assert!(store.get(&id).unwrap().finished_ms.is_some());
}

#[tokio::test]
async fn retries_a_failing_action_before_giving_up() {
    let dir = tempfile::tempdir().unwrap();
    let yaml = "  - id: flaky\n    run: echo x >> tries; test $(wc -l < tries) -ge 3\n    retry: { max: 2, backoff: 10ms }\n";
    let def = definition(yaml);
    let (engine, store) = engine();
    let id = engine.run(&def, context(&dir, &def)).await;
    assert_eq!(store.get(&id).unwrap().status, RunStatus::Completed);
    let tries = std::fs::read_to_string(dir.path().join("tries")).unwrap();
    assert_eq!(tries.lines().count(), 3);
}

#[tokio::test]
async fn cancelling_ends_the_run_and_skips_later_actions() {
    let dir = tempfile::tempdir().unwrap();
    let def = definition("  - id: slow\n    run: sleep 300\n  - id: later\n    run: touch ran\n");
    let (engine, store) = engine();
    let ctx = context(&dir, &def);
    let cancel = ctx.cancel.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(200)).await;
        cancel.cancel();
    });
    let id = engine.run(&def, ctx).await;
    assert_eq!(store.get(&id).unwrap().status, RunStatus::Cancelled);
    assert!(!dir.path().join("ran").exists());
    let rows = store.evidence_after(&id, 0, 100);
    assert_eq!(
        steps(&rows).last(),
        Some(&("slow".to_string(), StepStatus::Cancelled))
    );
}

#[tokio::test]
async fn refusals_skip_the_run_without_spawning_anything() {
    let dir = tempfile::tempdir().unwrap();
    let def = definition("  - id: a\n    run: touch ran\n");
    let (engine, store) = engine();
    let mut untrusted = context(&dir, &def);
    untrusted.trusted = false;
    let mut unapproved = context(&dir, &def);
    unapproved.approved_fingerprint = Some("stale".into());
    let mut missing = context(&dir, &def);
    missing.approved_fingerprint = None;
    for (ctx, reason) in [
        (untrusted, "not trusted"),
        (unapproved, "not approved"),
        (missing, "not approved"),
    ] {
        let id = engine.run(&def, ctx).await;
        assert_eq!(store.get(&id).unwrap().status, RunStatus::Skipped);
        let rows = store.evidence_after(&id, 0, 10);
        assert!(matches!(&rows[0].data, EvidenceData::Note { text } if text.contains(reason)));
    }
    assert!(!dir.path().join("ran").exists());
}

#[tokio::test]
async fn a_disabled_workflow_is_skipped() {
    let dir = tempfile::tempdir().unwrap();
    let mut def = definition("  - id: a\n    run: touch ran\n");
    def.enabled = false;
    let (engine, store) = engine();
    let id = engine.run(&def, context(&dir, &def)).await;
    assert_eq!(store.get(&id).unwrap().status, RunStatus::Skipped);
    assert!(!dir.path().join("ran").exists());
}

struct Fixed(Outcome);

#[async_trait]
impl Executor for Fixed {
    async fn execute(&self, _ctx: &ActionContext<'_>) -> Outcome {
        self.0.clone()
    }
}

#[tokio::test]
async fn unregistered_kinds_fail_and_other_kinds_are_unaffected() {
    let dir = tempfile::tempdir().unwrap();
    let def = definition("  - id: a\n    uses: remote\n");
    let (engine, store) = engine();
    let id = engine.run(&def, context(&dir, &def)).await;
    assert_eq!(store.get(&id).unwrap().status, RunStatus::Failed);
    let rows = store.evidence_after(&id, 0, 10);
    assert!(rows.iter().any(|r| matches!(&r.data,
        EvidenceData::Step { output: Some(m), .. } if m.contains("no executor registered for kind `remote`"))));

    let mut registry = ExecutorRegistry::with_command();
    registry.register("remote", Arc::new(Fixed(Outcome::Succeeded)));
    let store = Arc::new(MemoryRunStore::default());
    let engine = Engine::new(registry, store.clone());
    let mixed = definition("  - id: a\n    uses: remote\n  - id: b\n    run: echo ok\n");
    let id = engine.run(&mixed, context(&dir, &mixed)).await;
    assert_eq!(store.get(&id).unwrap().status, RunStatus::Completed);
}

#[tokio::test]
async fn terminal_states_are_final() {
    let store = MemoryRunStore::default();
    let run = store.create_run("w", "f", TriggerEvent::manual());
    assert!(store.set_status(&run.id, RunStatus::Running));
    assert!(store.set_status(&run.id, RunStatus::Failed));
    assert!(!store.set_status(&run.id, RunStatus::Completed));
    assert_eq!(store.get(&run.id).unwrap().status, RunStatus::Failed);
    assert_eq!(
        store.append("missing", EvidenceData::Note { text: "x".into() }),
        None
    );
}

#[tokio::test]
async fn create_hands_out_the_id_before_execution_and_prune_keeps_running_runs() {
    let dir = tempfile::tempdir().unwrap();
    let def = definition("  - id: a\n    run: echo ok\n");
    let (engine, store) = engine();
    let id = engine.create(&def, TriggerEvent::manual());
    assert_eq!(store.get(&id).unwrap().status, RunStatus::Pending);
    engine.execute(&id, &def, context(&dir, &def)).await;
    assert_eq!(store.get(&id).unwrap().status, RunStatus::Completed);

    let finished: Vec<_> = (0..3)
        .map(|_| {
            let run = store.create_run("w", "f", TriggerEvent::manual());
            store.set_status(&run.id, RunStatus::Completed);
            run.id
        })
        .collect();
    let running = store.create_run("w", "f", TriggerEvent::manual());
    store.set_status(&running.id, RunStatus::Running);
    store.append(&finished[0], EvidenceData::Note { text: "x".into() });

    assert_eq!(store.prune(2), 3);
    let kept: Vec<_> = store.list().into_iter().map(|r| r.id).collect();
    assert_eq!(kept, [finished[2].clone(), running.id.clone()]);
    assert!(store.evidence_after(&finished[0], 0, 10).is_empty());
    assert_eq!(store.prune(0), 1, "only the finished run is evictable");
    assert_eq!(store.get(&running.id).unwrap().status, RunStatus::Running);
}

struct FatalOnce(std::sync::atomic::AtomicU32);

#[async_trait]
impl Executor for FatalOnce {
    async fn execute(&self, _ctx: &ActionContext<'_>) -> Outcome {
        self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Outcome::Fatal {
            message: "effect unknown".into(),
        }
    }
}

#[tokio::test]
async fn a_fatal_outcome_fails_the_step_without_consuming_its_retries() {
    let dir = tempfile::tempdir().unwrap();
    let def = definition("  - id: once\n    run: ignored\n    retry: { max: 3 }\n");
    let store = Arc::new(MemoryRunStore::default());
    let executor = Arc::new(FatalOnce(Default::default()));
    let mut registry = ExecutorRegistry::default();
    registry.register("command", executor.clone());
    let engine = Engine::new(registry, store.clone());
    let id = engine.run(&def, context(&dir, &def)).await;
    assert_eq!(store.get(&id).unwrap().status, RunStatus::Failed);
    assert_eq!(executor.0.load(std::sync::atomic::Ordering::SeqCst), 1);
    let rows = store.evidence_after(&id, 0, 100);
    assert!(rows.iter().any(|row| matches!(&row.data,
        EvidenceData::Step { status: StepStatus::Failed, output: Some(text), .. } if text == "effect unknown")));
    assert!(
        !rows.iter().any(
            |row| matches!(&row.data, EvidenceData::Note { text } if text.contains("retrying"))
        )
    );
}
