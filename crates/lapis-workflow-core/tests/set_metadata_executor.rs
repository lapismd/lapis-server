mod common;

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use common::{Collect, definition};
use lapis_workflow_core::definition::Definition;
use lapis_workflow_core::engine::{Engine, RunContext};
use lapis_workflow_core::executor::{
    ActionContext, CancelToken, Executor, ExecutorRegistry, Frontmatter, MAX_CONFLICT_RETRIES,
    NoteWriter, Outcome, SetMetadataExecutor, WriteError,
};
use lapis_workflow_core::run::{MemoryRunStore, OwnWrite, RunStatus, RunStore, TriggerEvent};
use serde_json::{Value, json};

#[derive(Default)]
struct Note {
    version: u64,
    frontmatter: Frontmatter,
}

/// An in-memory vault. `conflicts` makes that many writes lose a race.
#[derive(Default)]
struct FakeWriter {
    notes: Mutex<BTreeMap<String, Note>>,
    conflicts: Mutex<u32>,
    writes: Mutex<Vec<(String, OwnWrite)>>,
}

impl FakeWriter {
    fn with_note(path: &str, frontmatter: Value) -> Arc<Self> {
        let writer = Arc::new(Self::default());
        let frontmatter = frontmatter.as_object().unwrap().clone();
        writer.notes.lock().unwrap().insert(
            path.into(),
            Note {
                version: 1,
                frontmatter,
            },
        );
        writer
    }

    fn get(&self, path: &str) -> Value {
        Value::Object(self.notes.lock().unwrap()[path].frontmatter.clone())
    }
}

#[async_trait]
impl NoteWriter for FakeWriter {
    async fn read_frontmatter(&self, path: &str) -> Result<(String, Frontmatter), WriteError> {
        let notes = self.notes.lock().unwrap();
        let note = notes
            .get(path)
            .ok_or_else(|| WriteError::Other("no such note".into()))?;
        Ok((note.version.to_string(), note.frontmatter.clone()))
    }

    async fn write_frontmatter_if_version(
        &self,
        path: &str,
        version: &str,
        frontmatter: &Frontmatter,
        attribution: &OwnWrite,
    ) -> Result<(), WriteError> {
        let mut notes = self.notes.lock().unwrap();
        let note = notes
            .get_mut(path)
            .ok_or_else(|| WriteError::Other("no such note".into()))?;
        let mut conflicts = self.conflicts.lock().unwrap();
        if *conflicts > 0 {
            *conflicts -= 1;
            note.version += 1; // someone else wrote first
            return Err(WriteError::Conflict);
        }
        if note.version.to_string() != version {
            return Err(WriteError::Conflict);
        }
        note.version += 1;
        note.frontmatter = frontmatter.clone();
        self.writes
            .lock()
            .unwrap()
            .push((path.into(), attribution.clone()));
        Ok(())
    }
}

async fn run(writer: &Arc<FakeWriter>, with: &str, event_path: Option<&str>) -> (Outcome, String) {
    let def = definition(&format!(
        "  - id: meta\n    uses: set-metadata\n    with: {with}\n"
    ));
    let dir = tempfile::tempdir().unwrap();
    let mut env = BTreeMap::from([
        ("LAPIS_WORKFLOW_RUN_ID".to_string(), "run-7".to_string()),
        ("LAPIS_WORKFLOW_NAME".to_string(), "t".to_string()),
    ]);
    if let Some(path) = event_path {
        env.insert("LAPIS_EVENT_PATH".into(), path.into());
    }
    let (sink, cancel, secrets) = (Collect::default(), CancelToken::default(), vec![]);
    let ctx = ActionContext {
        action: &def.actions[0],
        vault_root: dir.path(),
        secrets: &secrets,
        env: &env,
        cancel: &cancel,
        sink: &sink,
    };
    let outcome = SetMetadataExecutor::new(writer.clone()).execute(&ctx).await;
    (outcome, sink.text())
}

#[tokio::test]
async fn adds_updates_and_removes_properties_attributed_to_the_run() {
    let writer = FakeWriter::with_note("a.md", json!({ "status": "open", "old": 1, "keep": true }));
    let with = "{ path: a.md, set: { status: done, n: 2 }, remove: [old, absent] }";
    let (outcome, evidence) = run(&writer, with, None).await;
    assert_eq!(outcome, Outcome::Succeeded);
    assert_eq!(
        writer.get("a.md"),
        json!({ "status": "done", "keep": true, "n": 2 })
    );
    assert!(evidence.contains("set status") && evidence.contains("removed old"));
    let writes = writer.writes.lock().unwrap();
    assert_eq!(writes[0].1.run_id, "run-7");
    assert_eq!(writes[0].1.workflow, "t");
}

#[tokio::test]
async fn only_if_missing_leaves_existing_properties_untouched() {
    let writer = FakeWriter::with_note("a.md", json!({ "status": "open", "empty": null }));
    let with =
        "{ path: a.md, set: { status: done, empty: filled, fresh: 1 }, only_if_missing: true }";
    assert_eq!(run(&writer, with, None).await.0, Outcome::Succeeded);
    assert_eq!(
        writer.get("a.md"),
        json!({ "status": "open", "empty": "filled", "fresh": 1 })
    );
    let again = run(&writer, with, None).await;
    assert!(again.1.contains("no change"));
    assert_eq!(
        writer.writes.lock().unwrap().len(),
        1,
        "an unchanged note is not rewritten"
    );
}

#[tokio::test]
async fn a_conflict_retries_against_the_fresh_version_then_succeeds() {
    let writer = FakeWriter::with_note("a.md", json!({}));
    *writer.conflicts.lock().unwrap() = 2;
    let (outcome, evidence) = run(&writer, "{ path: a.md, set: { x: 1 } }", None).await;
    assert_eq!(outcome, Outcome::Succeeded);
    assert_eq!(writer.get("a.md"), json!({ "x": 1 }));
    assert_eq!(evidence.matches("retrying").count(), 2);
}

#[tokio::test]
async fn persistent_conflicts_fail_after_a_bounded_number_of_retries() {
    let writer = FakeWriter::with_note("a.md", json!({}));
    *writer.conflicts.lock().unwrap() = 100;
    let (outcome, evidence) = run(&writer, "{ path: a.md, set: { x: 1 } }", None).await;
    assert!(matches!(outcome, Outcome::Failed { message, .. } if message.contains("conflict")));
    assert_eq!(
        evidence.matches("retrying").count() as u32,
        MAX_CONFLICT_RETRIES
    );
    assert_eq!(
        *writer.conflicts.lock().unwrap(),
        100 - (MAX_CONFLICT_RETRIES + 1)
    );
}

#[tokio::test]
async fn the_path_defaults_to_the_event_path() {
    let writer = FakeWriter::with_note("Inbox/a.md", json!({}));
    let (outcome, _) = run(&writer, "{ set: { seen: true } }", Some("Inbox/a.md")).await;
    assert_eq!(outcome, Outcome::Succeeded);
    assert_eq!(writer.get("Inbox/a.md"), json!({ "seen": true }));
    let (outcome, _) = run(&writer, "{ set: { seen: true } }", None).await;
    assert!(matches!(outcome, Outcome::Failed { .. }));
}

#[tokio::test]
async fn paths_outside_the_vault_are_refused_before_any_read() {
    let writer = FakeWriter::with_note("a.md", json!({}));
    for bad in ["../a.md", "/etc/passwd", "x/../../a.md", ""] {
        let with = format!("{{ path: \"{bad}\", set: {{ x: 1 }} }}");
        let (outcome, _) = run(&writer, &with, None).await;
        assert!(matches!(outcome, Outcome::Failed { .. }), "{bad}");
    }
    assert_eq!(writer.get("a.md"), json!({}));
}

#[cfg(unix)]
#[test]
fn a_symlink_that_leaves_the_vault_is_refused() {
    use lapis_workflow_core::executor::confine_file;
    let (vault, outside) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    std::fs::write(outside.path().join("secret.md"), "x").unwrap();
    std::os::unix::fs::symlink(outside.path(), vault.path().join("link")).unwrap();
    assert!(confine_file(vault.path(), "link/secret.md").is_err());
    assert_eq!(
        confine_file(vault.path(), "./new/dir/n.md").unwrap(),
        "new/dir/n.md"
    );
}

fn engine_with(writer: Arc<FakeWriter>) -> (Engine, Arc<MemoryRunStore>) {
    let mut registry = ExecutorRegistry::with_defaults();
    registry.register("set-metadata", Arc::new(SetMetadataExecutor::new(writer)));
    let store = Arc::new(MemoryRunStore::default());
    (Engine::new(registry, store.clone()), store)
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

#[tokio::test]
async fn through_the_engine_a_templated_write_carries_the_run_id_and_chain_depth() {
    let writer = FakeWriter::with_note("Inbox/a.md", json!({}));
    let def = definition(
        "  - id: m\n    uses: set-metadata\n    with: { set: { source: \"${{ event.path }}\", depth: \"${{ event.chain_depth }}\" } }\n",
    );
    let dir = tempfile::tempdir().unwrap();
    let event = TriggerEvent::with_payload("note", json!({ "path": "Inbox/a.md" }))
        .unwrap()
        .with_chain_depth(2);
    let (engine, store) = engine_with(writer.clone());
    let id = engine.run(&def, context(&dir, &def, event)).await;
    assert_eq!(store.get(&id).unwrap().status, RunStatus::Completed);
    assert_eq!(
        writer.get("Inbox/a.md"),
        json!({ "source": "Inbox/a.md", "depth": 2 })
    );
    let writes = writer.writes.lock().unwrap();
    assert_eq!(
        (writes[0].1.run_id.as_str(), writes[0].1.chain_depth),
        (id.as_str(), 2)
    );
}
