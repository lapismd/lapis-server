use std::collections::BTreeMap;

use lapis_workflow_core::run::{
    ChainDecision, MAX_CHAIN_DEPTH, MAX_PAYLOAD_BYTES, OwnWrite, TriggerEvent, decide_chain,
};
use serde_json::json;

fn write(workflow: &str, depth: u32) -> OwnWrite {
    OwnWrite {
        run_id: "r1".into(),
        workflow: workflow.into(),
        chain_depth: depth,
    }
}

#[test]
fn a_user_change_starts_a_chain_at_depth_zero() {
    assert_eq!(
        decide_chain(None, "w", false),
        ChainDecision::Run { chain_depth: 0 }
    );
}

#[test]
fn a_workflows_own_write_is_ignored_unless_opted_in() {
    let own = write("w", 0);
    assert_eq!(
        decide_chain(Some(&own), "w", false),
        ChainDecision::IgnoreOwnWrite
    );
    assert_eq!(
        decide_chain(Some(&own), "w", true),
        ChainDecision::Run { chain_depth: 1 }
    );
    assert!(ChainDecision::IgnoreOwnWrite.reason().is_some());
}

#[test]
fn another_workflows_write_chains_with_an_incremented_depth() {
    assert_eq!(
        decide_chain(Some(&write("other", 2)), "w", false),
        ChainDecision::Run { chain_depth: 3 }
    );
}

#[test]
fn an_opted_in_chain_stops_at_the_depth_limit_and_says_why() {
    let mut depth = 0;
    let stopped = loop {
        match decide_chain(Some(&write("w", depth)), "w", true) {
            ChainDecision::Run { chain_depth } => depth = chain_depth,
            other => break other,
        }
    };
    assert_eq!(depth, MAX_CHAIN_DEPTH);
    let ChainDecision::DepthLimit { depth: hit, max } = stopped else {
        panic!("expected the depth limit")
    };
    assert_eq!((hit, max), (MAX_CHAIN_DEPTH + 1, MAX_CHAIN_DEPTH));
    assert!(stopped.reason().unwrap().contains("exceeds"));
}

#[test]
fn chain_depth_lives_on_the_event_payload() {
    let event = TriggerEvent::with_payload("note", json!({ "path": "a.md" })).unwrap();
    assert_eq!(event.chain_depth(), 0);
    let deeper = event.with_chain_depth(3);
    assert_eq!(deeper.chain_depth(), 3);
    assert_eq!(deeper.payload["path"], "a.md");
    assert_eq!(TriggerEvent::manual().with_chain_depth(2).chain_depth(), 2);
}

#[test]
fn oversized_payloads_are_refused() {
    let big = json!({ "text": "x".repeat(MAX_PAYLOAD_BYTES) });
    assert!(TriggerEvent::with_payload("note", big).is_err());
}

#[test]
fn own_write_identity_is_read_from_the_engine_environment() {
    let env = BTreeMap::from([
        ("LAPIS_WORKFLOW_RUN_ID".to_string(), "run-9".to_string()),
        ("LAPIS_WORKFLOW_NAME".to_string(), "w".to_string()),
        ("LAPIS_WORKFLOW_CHAIN_DEPTH".to_string(), "2".to_string()),
    ]);
    assert_eq!(
        OwnWrite::from_env(&env),
        Some(write("w", 2)).map(|mut w| {
            w.run_id = "run-9".into();
            w
        })
    );
    assert_eq!(OwnWrite::from_env(&BTreeMap::new()), None);
}
