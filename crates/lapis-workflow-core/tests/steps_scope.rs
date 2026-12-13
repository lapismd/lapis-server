//! SRV-WFL-039 and SRV-WFL-040: `steps.<id>.output`, `run.started_at` and `run.local_date`.
mod common;

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use common::definition;
use lapis_workflow_core::definition::Definition;
use lapis_workflow_core::engine::{Engine, RunContext};
use lapis_workflow_core::executor::{
    ActionContext, CancelToken, Executor, ExecutorRegistry, Outcome,
};
use lapis_workflow_core::run::{Clock, MemoryRunStore, RunStatus, RunStore, TriggerEvent};
use serde_json::{Value, json};

struct Fixed(u64);

impl Clock for Fixed {
    fn now_ms(&self) -> u64 {
        self.0
    }
}

/// Records each rendered input; `fail` makes the step fail, `big` returns a large output.
#[derive(Default)]
struct Provider {
    seen: Mutex<Vec<(String, Value, Vec<String>)>>,
}

#[async_trait]
impl Executor for Provider {
    async fn execute(&self, ctx: &ActionContext<'_>) -> Outcome {
        let plugin = ctx.action.plugin_action.as_ref().unwrap();
        let input = serde_json::to_value(&plugin.input).unwrap();
        let env_keys = ctx.env.keys().cloned().collect();
        self.seen
            .lock()
            .unwrap()
            .push((ctx.action.id.clone(), input.clone(), env_keys));
        match plugin.action.as_str() {
            "a.fail" => Outcome::Failed {
                message: "no".into(),
                exit_code: None,
            },
            "a.big" => {
                ctx.sink.output(json!({ "text": "x".repeat(20_000) }));
                Outcome::Succeeded
            }
            "a.snap" => {
                ctx.sink
                    .output(json!({ "snapshot": { "version": "v7" }, "task": { "id": 1 } }));
                Outcome::Succeeded
            }
            _ => {
                ctx.sink.output(json!({ "version": "v1", "n": input["n"] }));
                Outcome::Succeeded
            }
        }
    }
}

async fn run(def: &Definition, provider: &Arc<Provider>) -> (RunStatus, Arc<MemoryRunStore>) {
    let store = Arc::new(MemoryRunStore::default());
    let mut registry = ExecutorRegistry::default();
    registry.register("plugin-action", provider.clone());
    // 2023-11-14T22:13:20Z, which is already the 15th in Auckland.
    let engine = Engine::new(registry, store.clone()).with_time(
        Arc::new(Fixed(1_700_000_000_000)),
        chrono_tz::Pacific::Auckland,
    );
    let dir = tempfile::tempdir().unwrap();
    let id = engine
        .run(
            def,
            RunContext {
                vault_root: dir.path().to_path_buf(),
                trusted: true,
                approved_fingerprint: Some(def.fingerprint()),
                secrets: vec![],
                cancel: CancelToken::default(),
                event: TriggerEvent::manual(),
            },
        )
        .await;
    (store.get(&id).unwrap().status, store)
}

fn plugin(id: &str, action: &str, input: &str) -> String {
    format!("  - id: {id}\n    plugin-action: {{ action: {action}, input: {input} }}\n")
}

#[tokio::test]
async fn a_later_step_reads_an_earlier_steps_typed_output_and_the_run_clock() {
    let def = definition(&format!(
        "{}{}",
        plugin("get", "a.get", "{ n: 5 }"),
        plugin(
            "next",
            "a.next",
            "{ version: \"${{ steps.get.output.version }}\", n: \"${{ steps.get.output.n }}\", date: \"${{ run.local_date }}\", at: \"${{ run.started_at }}\" }"
        )
    ));
    let provider = Arc::new(Provider::default());
    let (status, _) = run(&def, &provider).await;
    assert_eq!(status, RunStatus::Completed);
    let seen = provider.seen.lock().unwrap();
    assert_eq!(
        seen[1].1,
        json!({
            "version": "v1", "n": 5,
            "date": "2023-11-15", "at": "2023-11-14T22:13:20.000Z"
        })
    );
    assert!(
        seen[1]
            .2
            .iter()
            .all(|key| !key.to_lowercase().contains("steps")),
        "step outputs are not exported to the environment: {:?}",
        seen[1].2
    );
}

#[tokio::test]
async fn a_nested_output_field_is_read_by_path_and_a_missing_top_level_field_is_null() {
    let def = definition(&format!(
        "{}{}",
        plugin("get", "a.snap", "{}"),
        plugin(
            "next",
            "a.next",
            "{ nested: \"${{ steps.get.output.snapshot.version }}\", flat: \"${{ steps.get.output.version }}\" }"
        )
    ));
    let provider = Arc::new(Provider::default());
    assert_eq!(run(&def, &provider).await.0, RunStatus::Completed);
    assert_eq!(
        provider.seen.lock().unwrap()[1].1,
        json!({ "nested": "v7", "flat": null })
    );
}

#[tokio::test]
async fn a_step_that_has_not_run_or_failed_reads_as_null() {
    let def = definition(&format!(
        "{}{}",
        plugin(
            "early",
            "a.get",
            "{ v: \"${{ steps.later.output.version }}\" }"
        ),
        plugin("later", "a.get", "{ n: 1 }"),
    ));
    let provider = Arc::new(Provider::default());
    assert_eq!(run(&def, &provider).await.0, RunStatus::Completed);
    assert_eq!(provider.seen.lock().unwrap()[0].1, json!({ "v": null }));

    let failing = definition(&format!(
        "{}{}",
        plugin("bad", "a.fail", "{}"),
        plugin(
            "after",
            "a.get",
            "{ v: \"${{ steps.bad.output.version }}\" }"
        ),
    ));
    let provider = Arc::new(Provider::default());
    assert_eq!(run(&failing, &provider).await.0, RunStatus::Failed);
    assert_eq!(
        provider.seen.lock().unwrap().len(),
        1,
        "the run stops at the failure"
    );
}

#[tokio::test]
async fn a_large_output_is_truncated_to_eight_kib() {
    let def = definition(&format!(
        "{}{}",
        plugin("big", "a.big", "{}"),
        plugin("use", "a.get", "{ t: \"${{ steps.big.output }}\" }"),
    ));
    let provider = Arc::new(Provider::default());
    assert_eq!(run(&def, &provider).await.0, RunStatus::Completed);
    let seen = provider.seen.lock().unwrap();
    let text = seen[1].1["t"].as_str().unwrap();
    assert_eq!(text.len(), 8 * 1024);
}

#[test]
fn steps_is_a_known_root_and_leaves_the_fingerprint_alone() {
    let plain = definition(&plugin("a", "a.get", "{ v: x }"));
    let reading = definition(&plugin("a", "a.get", "{ v: \"${{ steps.a.output }}\" }"));
    assert_ne!(
        plain.fingerprint(),
        reading.fingerprint(),
        "the text differs"
    );
    let same = definition(&plugin("a", "a.get", "{ v: \"${{ steps.a.output }}\" }"));
    assert_eq!(reading.fingerprint(), same.fingerprint());
}
