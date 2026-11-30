use lapis_plugin_jobs::{ExecutionLimits, JobHost, execute, execute_value};
use serde_json::{Value, json};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

#[derive(Default)]
struct Host {
    cancelled: AtomicBool,
    cancel_on_call: bool,
}
impl JobHost for Host {
    fn invoke(&self, action: &str, _: Value) -> Result<Value, String> {
        if self.cancel_on_call {
            self.cancelled.store(true, Ordering::Release);
        }
        match action {
            "state.load" => Ok(json!({"cursor":17})),
            _ => Err("Denied".into()),
        }
    }
    fn cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Acquire)
    }
}
fn value(source: &str) -> Result<Value, String> {
    execute_value(
        source,
        &json!({"project":"ledger"}),
        Arc::new(Host::default()),
        ExecutionLimits::default(),
    )
}
#[test]
fn native_service_returns_synchronous_and_awaited_json() {
    assert_eq!(
        value("export function run(ctx){return {project:ctx.project,items:[1,true,null]}} ")
            .unwrap(),
        json!({"project":"ledger","items":[1,true,null]})
    );
    assert_eq!(
        value("export async function run(ctx){await Promise.resolve();return ctx.state.load()}")
            .unwrap(),
        json!({"cursor":17})
    );
    assert_eq!(value("export function run(){}").unwrap(), Value::Null);
}
#[test]
fn unrepresentable_or_oversized_results_fail_without_exposing_data() {
    for source in [
        "export function run(){const a={};a.self=a;return a}",
        "export function run(){return 1n}",
        "export function run(){return ()=>1}",
        "export function run(){return {data:'x'.repeat(1024*1024)}}",
    ] {
        assert!(value(source).is_err(), "{source}");
    }
}
#[test]
fn ordinary_jobs_keep_ignoring_their_return_values() {
    execute(
        "export function run(){const a={};a.self=a;return a}",
        &Value::Null,
        Arc::new(Host::default()),
        ExecutionLimits::default(),
    )
    .unwrap();
    execute(
        "export async function run(){return 1n}",
        &Value::Null,
        Arc::new(Host::default()),
        ExecutionLimits::default(),
    )
    .unwrap();
}
#[test]
fn rejected_promises_and_cancelled_callbacks_cannot_publish_results() {
    assert!(value("export async function run(){throw Error('no result')}").is_err());
    let host = Arc::new(Host {
        cancelled: AtomicBool::new(false),
        cancel_on_call: true,
    });
    assert!(
        execute_value(
            "export function run(ctx){try{ctx.state.load()}catch{}return {ok:true}}",
            &Value::Null,
            host,
            ExecutionLimits::default()
        )
        .is_err()
    );
}
#[test]
fn result_serialization_obeys_the_existing_deadline() {
    let start = Instant::now();
    let result = execute_value(
        "export function run(){return {toJSON(){while(true){}}}}",
        &Value::Null,
        Arc::new(Host::default()),
        ExecutionLimits {
            duration: Duration::from_millis(10),
            ..ExecutionLimits::default()
        },
    );
    assert!(result.is_err());
    assert!(start.elapsed() < Duration::from_secs(2));
}
#[test]
fn result_evaluation_retains_the_existing_sandbox_boundary() {
    assert_eq!(value("export function run(){return ['fetch','process','require','window','document','__jobInvoke','__jobContext'].map(k=>typeof globalThis[k])}").unwrap(), json!(["undefined","undefined","undefined","undefined","undefined","undefined","undefined"]));
}
