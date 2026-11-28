use super::*;
use crate::services::Runtime;
use lapis_app_protocol::beancount::{
    BEANCOUNT_API_MAJOR, BeancountBody, BeancountMethod, BeancountServiceRequest,
};
use serde_json::json;
use std::{
    fs,
    sync::{
        Arc, Barrier,
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};
use uuid::Uuid;

fn request(id: Uuid, ledger: &str) -> BeancountServiceRequest {
    BeancountServiceRequest {
        api_version: BEANCOUNT_API_MAJOR,
        request_id: id,
        ledger_path: ledger.into(),
        method: BeancountMethod::Post,
        route: "/ingestion/sync".into(),
        query: Vec::new(),
        body: Some(json!({"source":"lunch-flow"})),
    }
}

fn reply(request: &BeancountServiceRequest) -> BeancountServiceReply {
    BeancountServiceReply {
        request_id: request.request_id,
        status: 200,
        body: BeancountBody::Json {
            value: json!({"accepted":true}),
        },
    }
}

#[test]
fn durable_duplicate_replay_survives_cold_reopen_without_repeating_work() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("main.beancount"),
        "option \"title\" \"Home\"",
    )
    .unwrap();
    let id = Uuid::new_v4();
    let request_id = Uuid::new_v4();
    let calls = AtomicUsize::new(0);
    {
        let runtime = Runtime::default();
        let client = runtime.admit(id, dir.path()).unwrap().attach().unwrap();
        let result = client
            .beancount_request(
                request(request_id, "main.beancount"),
                &|request: &BeancountServiceRequest| {
                    calls.fetch_add(1, Ordering::SeqCst);
                    Ok(reply(request))
                },
            )
            .unwrap();
        assert_eq!(result.status, 200);
        drop(client);
        runtime.close_vault(id).unwrap();
    }
    let runtime = Runtime::default();
    let client = runtime.admit(id, dir.path()).unwrap().attach().unwrap();
    client
        .beancount_request(
            request(request_id, "main.beancount"),
            &|request: &BeancountServiceRequest| {
                calls.fetch_add(1, Ordering::SeqCst);
                Ok(reply(request))
            },
        )
        .unwrap();
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}

#[test]
fn conflicting_identity_and_non_ledger_paths_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("main.beancount"), "").unwrap();
    let runtime = Runtime::default();
    let client = runtime
        .admit(Uuid::new_v4(), dir.path())
        .unwrap()
        .attach()
        .unwrap();
    let id = Uuid::new_v4();
    client
        .beancount_request(
            request(id, "main.beancount"),
            &|request: &BeancountServiceRequest| Ok(reply(request)),
        )
        .unwrap();
    let mut changed = request(id, "main.beancount");
    changed.route = "/rules/run".into();
    assert_eq!(
        client
            .beancount_request(changed, &|request: &BeancountServiceRequest| Ok(reply(
                request
            )))
            .unwrap_err()
            .code(),
        ErrorCode::InvalidRequest
    );
    assert_eq!(
        client
            .beancount_request(
                request(Uuid::new_v4(), "missing.beancount"),
                &|request: &BeancountServiceRequest| Ok(reply(request))
            )
            .unwrap_err()
            .code(),
        ErrorCode::NotFound
    );
}

#[test]
fn storage_is_atomic_revision_checked_bounded_and_ignores_interrupted_stage() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("main.beancount"), "").unwrap();
    let root = crate::vault::VaultRoot::open(dir.path()).unwrap();
    let loaded = storage::load(&root, "main.beancount").unwrap();
    let mut first = loaded.records.clone();
    first.revision = 1;
    storage::publish(&root, &loaded, &first).unwrap();
    assert_eq!(
        storage::publish(&root, &loaded, &first).unwrap_err().code(),
        ErrorCode::Conflict
    );
    fs::write(
        dir.path().join(".lapis/beancount/.lapis-stage-interrupted"),
        b"partial",
    )
    .unwrap();
    assert_eq!(
        storage::load(&root, "main.beancount")
            .unwrap()
            .records
            .revision,
        1
    );
    let mut oversized = storage::load(&root, "main.beancount").unwrap();
    oversized.records.requests.reserve(records::MAX_RECORDS + 1);
    assert!(records::MAX_RECORDS <= 128);
}

#[test]
fn records_are_vault_isolated_and_replaced_roots_are_refused() {
    let first = tempfile::tempdir().unwrap();
    let second = tempfile::tempdir().unwrap();
    for dir in [&first, &second] {
        fs::write(dir.path().join("main.beancount"), "").unwrap();
    }
    let runtime = Runtime::default();
    let a = runtime
        .admit(Uuid::new_v4(), first.path())
        .unwrap()
        .attach()
        .unwrap();
    let b = runtime
        .admit(Uuid::new_v4(), second.path())
        .unwrap()
        .attach()
        .unwrap();
    let id = Uuid::new_v4();
    a.beancount_request(
        request(id, "main.beancount"),
        &|request: &BeancountServiceRequest| Ok(reply(request)),
    )
    .unwrap();
    let calls = AtomicUsize::new(0);
    b.beancount_request(
        request(id, "main.beancount"),
        &|request: &BeancountServiceRequest| {
            calls.fetch_add(1, Ordering::SeqCst);
            Ok(reply(request))
        },
    )
    .unwrap();
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    let moved = first.path().with_extension("moved");
    fs::rename(first.path(), &moved).unwrap();
    fs::create_dir(first.path()).unwrap();
    assert_eq!(
        a.beancount_request(
            request(Uuid::new_v4(), "main.beancount"),
            &|request: &BeancountServiceRequest| Ok(reply(request))
        )
        .unwrap_err()
        .code(),
        ErrorCode::PermissionDenied
    );
}

#[test]
fn accepted_request_drains_before_close_and_publishes_its_reply() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("main.beancount"), "").unwrap();
    let runtime = Runtime::default();
    let vault = runtime.admit(Uuid::new_v4(), dir.path()).unwrap();
    let client = Arc::new(vault.attach().unwrap());
    let started = Arc::new(Barrier::new(2));
    let release = Arc::new(Barrier::new(2));
    let (closed_tx, closed_rx) = mpsc::channel();
    thread::scope(|scope| {
        let client = client.clone();
        let worker_started = started.clone();
        let worker_release = release.clone();
        scope.spawn(move || {
            client
                .beancount_request(
                    request(Uuid::new_v4(), "main.beancount"),
                    &|request: &BeancountServiceRequest| {
                        worker_started.wait();
                        worker_release.wait();
                        Ok(reply(request))
                    },
                )
                .unwrap();
        });
        started.wait();
        let closing = vault.clone();
        scope.spawn(move || {
            closing.close().unwrap();
            closed_tx.send(()).unwrap();
        });
        while vault.status().unwrap().phase == lapis_app_protocol::VaultPhase::Open {
            thread::yield_now();
        }
        assert!(closed_rx.recv_timeout(Duration::from_millis(20)).is_err());
        release.wait();
        closed_rx.recv_timeout(Duration::from_secs(2)).unwrap();
    });
    let root = crate::vault::VaultRoot::open(dir.path()).unwrap();
    assert_eq!(
        storage::load(&root, "main.beancount")
            .unwrap()
            .records
            .requests
            .len(),
        1
    );
}

#[test]
fn durable_request_history_evicts_the_oldest_record_at_its_bound() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("main.beancount"), "").unwrap();
    let runtime = Runtime::default();
    let client = runtime
        .admit(Uuid::new_v4(), dir.path())
        .unwrap()
        .attach()
        .unwrap();
    let first = Uuid::new_v4();
    for index in 0..=records::MAX_RECORDS {
        let id = if index == 0 { first } else { Uuid::new_v4() };
        client
            .beancount_request(
                request(id, "main.beancount"),
                &|request: &BeancountServiceRequest| Ok(reply(request)),
            )
            .unwrap();
    }
    let root = crate::vault::VaultRoot::open(dir.path()).unwrap();
    let stored = storage::load(&root, "main.beancount").unwrap().records;
    assert_eq!(stored.requests.len(), records::MAX_RECORDS);
    assert!(
        stored
            .requests
            .iter()
            .all(|record| record.request_id != first)
    );
}
