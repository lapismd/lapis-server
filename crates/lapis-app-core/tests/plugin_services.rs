use lapis_app_core::{
    credentials::PluginGrants,
    services::{Runtime, Work, plugin_services::PluginServiceRegistry},
};
use lapis_app_protocol::{ErrorCode, plugin_services::*};
use serde_json::json;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
use uuid::Uuid;

fn registry(calls: Arc<AtomicUsize>) -> PluginServiceRegistry {
    let mut registry = PluginServiceRegistry::default();
    registry
        .register(
            "example",
            1,
            &["refresh"],
            PluginGrants::parse("approved").unwrap(),
            Arc::new(
                move |plugin: &str, work: Arc<Work>, call: PluginServiceCall| {
                    assert_eq!(plugin, "approved");
                    assert!(!work.cancellation_requested());
                    calls.fetch_add(1, Ordering::SeqCst);
                    Ok(call.input)
                },
            ),
        )
        .unwrap();
    registry
}

fn opened(reply: PluginServiceReply) -> Uuid {
    match reply {
        PluginServiceReply::Opened { lease } => lease,
        _ => panic!("expected lease"),
    }
}

fn call(lease: Uuid) -> PluginServiceCommand {
    PluginServiceCommand::Call {
        lease,
        request: PluginServiceCall {
            service: "example".into(),
            version: 1,
            operation: "refresh".into(),
            input: json!({"ok":true}),
        },
    }
}

#[test]
fn native_grants_and_client_leases_fence_retained_and_foreign_calls() {
    let directory = tempfile::tempdir().unwrap();
    let owner = Runtime::default()
        .admit(Uuid::new_v4(), directory.path())
        .unwrap();
    let a = owner.attach().unwrap();
    let b = owner.attach().unwrap();
    let calls = Arc::new(AtomicUsize::new(0));
    let registry = registry(calls.clone());
    assert_eq!(
        a.plugin_services(
            PluginServiceCommand::Open {
                plugin: "unapproved".into()
            },
            &registry
        )
        .err()
        .unwrap()
        .code(),
        ErrorCode::PermissionDenied
    );
    let lease = opened(
        a.plugin_services(
            PluginServiceCommand::Open {
                plugin: "approved".into(),
            },
            &registry,
        )
        .unwrap(),
    );
    assert!(b.plugin_services(call(lease), &registry).is_err());
    assert!(
        matches!(a.plugin_services(call(lease), &registry).unwrap(), PluginServiceReply::Value { value } if value == json!({"ok":true}))
    );
    a.plugin_services(PluginServiceCommand::Close { lease }, &registry)
        .unwrap();
    assert!(a.plugin_services(call(lease), &registry).is_err());
    let lease = opened(
        a.plugin_services(
            PluginServiceCommand::Open {
                plugin: "approved".into(),
            },
            &registry,
        )
        .unwrap(),
    );
    a.detach().unwrap();
    assert!(a.plugin_services(call(lease), &registry).is_err());
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}

#[test]
fn malformed_or_unregistered_calls_never_reach_handler() {
    let directory = tempfile::tempdir().unwrap();
    let owner = Runtime::default()
        .admit(Uuid::new_v4(), directory.path())
        .unwrap();
    let client = owner.attach().unwrap();
    let calls = Arc::new(AtomicUsize::new(0));
    let registry = registry(calls.clone());
    let lease = opened(
        client
            .plugin_services(
                PluginServiceCommand::Open {
                    plugin: "approved".into(),
                },
                &registry,
            )
            .unwrap(),
    );
    for (service, version, operation) in [
        ("other", 1, "refresh"),
        ("example", 2, "refresh"),
        ("example", 1, "unknown"),
        ("Example", 1, "refresh"),
    ] {
        let command = PluginServiceCommand::Call {
            lease,
            request: PluginServiceCall {
                service: service.into(),
                version,
                operation: operation.into(),
                input: json!(null),
            },
        };
        assert!(client.plugin_services(command, &registry).is_err());
    }
    assert_eq!(calls.load(Ordering::SeqCst), 0);
}

#[test]
fn closing_an_observer_fences_late_reply_without_replaying_accepted_work() {
    let directory = tempfile::tempdir().unwrap();
    let owner = Runtime::default()
        .admit(Uuid::new_v4(), directory.path())
        .unwrap();
    let client = Arc::new(owner.attach().unwrap());
    let (started_tx, started_rx) = std::sync::mpsc::channel();
    let (finish_tx, finish_rx) = std::sync::mpsc::channel();
    let finish_rx = std::sync::Mutex::new(finish_rx);
    let mut registry = PluginServiceRegistry::default();
    registry
        .register(
            "example",
            1,
            &["refresh"],
            PluginGrants::parse("approved").unwrap(),
            Arc::new(move |_, work, _| {
                started_tx.send(work).unwrap();
                finish_rx.lock().unwrap().recv().unwrap();
                Ok(json!("completed"))
            }),
        )
        .unwrap();
    let registry = Arc::new(registry);
    let lease = opened(
        client
            .plugin_services(
                PluginServiceCommand::Open {
                    plugin: "approved".into(),
                },
                &registry,
            )
            .unwrap(),
    );
    let worker = {
        let client = client.clone();
        let registry = registry.clone();
        std::thread::spawn(move || client.plugin_services(call(lease), &registry))
    };
    let retained_work = started_rx
        .recv_timeout(std::time::Duration::from_secs(5))
        .unwrap();
    client
        .plugin_services(PluginServiceCommand::Close { lease }, &registry)
        .unwrap();
    client.detach().unwrap();
    assert!(!retained_work.cancellation_requested());
    finish_tx.send(()).unwrap();
    assert_eq!(
        worker.join().unwrap().err().unwrap().code(),
        ErrorCode::PermissionDenied
    );
    // Native work remains usable independently of the retired observer.
    std::fs::write(directory.path().join("note.md"), "accepted").unwrap();
    assert_eq!(retained_work.read_text("note.md").unwrap().text, "accepted");
}

#[test]
fn wire_validation_and_native_json_limits_are_independent() {
    assert!(
        serde_json::from_value::<PluginServiceCommand>(
            json!({"kind":"open","plugin":"approved","extra":true})
        )
        .is_err()
    );
    assert!(
        serde_json::from_value::<PluginServiceCall>(
            json!({"service":"example","version":65536,"operation":"refresh","input":null})
        )
        .is_err()
    );
    assert!(!valid_service_value(&json!("x".repeat(1024 * 1024))));
    assert!(!valid_service_value(&json!(vec![0; 16384])));
    let mut value = json!(null);
    for _ in 0..33 {
        value = json!([value]);
    }
    assert!(!valid_service_value(&value));
    assert!(valid_service_value(
        &json!({"unicode":"銀行","items":[1,true,null]})
    ));
}

#[test]
fn registration_and_failed_output_are_bounded_without_replay() {
    let mut registry = PluginServiceRegistry::default();
    let handler: Arc<lapis_app_core::services::plugin_services::PluginServiceHandler> =
        Arc::new(|_, _, _| Ok(json!("x".repeat(1024 * 1024))));
    assert!(
        registry
            .register(
                "Invalid",
                1,
                &["refresh"],
                PluginGrants::default(),
                handler.clone()
            )
            .is_err()
    );
    assert!(
        registry
            .register(
                "example",
                1,
                &["refresh", "refresh"],
                PluginGrants::default(),
                handler.clone()
            )
            .is_err()
    );
    registry
        .register(
            "example",
            1,
            &["refresh"],
            PluginGrants::parse("approved").unwrap(),
            handler.clone(),
        )
        .unwrap();
    assert!(
        registry
            .register("example", 1, &["refresh"], PluginGrants::default(), handler)
            .is_err()
    );
    let directory = tempfile::tempdir().unwrap();
    let owner = Runtime::default()
        .admit(Uuid::new_v4(), directory.path())
        .unwrap();
    let client = owner.attach().unwrap();
    let lease = opened(
        client
            .plugin_services(
                PluginServiceCommand::Open {
                    plugin: "approved".into(),
                },
                &registry,
            )
            .unwrap(),
    );
    assert_eq!(
        client
            .plugin_services(call(lease), &registry)
            .err()
            .unwrap()
            .code(),
        ErrorCode::InvalidRequest
    );
}
