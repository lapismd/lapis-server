mod service_beancount_support;
use lapis_app_protocol::plugin_services::*;
use lapis_plugin_jobs::JobCommand;
use serde_json::{Value, json};
use service_beancount_support::Fixture;
use std::{
    fs,
    sync::{Arc, Mutex, mpsc},
    time::Duration,
};

#[test]
fn registered_bank_service_uses_shared_custody_and_persists_deduplicated_records() {
    let f = Fixture::new(true);
    let p = f.project();
    assert_eq!(
        f.call(
            "credential.status",
            json!({"project":p,"source":"bank-one"})
        )
        .unwrap()["configured"],
        false
    );
    let stored = f
        .call(
            "credential.set",
            json!({"project":p,"source":"bank-one","value":"synthetic-secret"}),
        )
        .unwrap();
    assert_eq!(stored, json!({"configured":true}));
    assert_eq!(
        f.call(
            "accounts.discover",
            json!({"project":p,"source":"bank-one"})
        )
        .unwrap()[0]["id"],
        "one"
    );
    f.call("connection.configure",json!({"project":p,"connection":{"id":"bank-one","accounts":[{"id":"one","sourceAccount":"Assets:Bank","defaultCurrency":"GBP"}],"config":{}}})).unwrap();
    for _ in 0..2 {
        f.call(
            "account.sync",
            json!({"project":p,"source":"bank-one","account":"one"}),
        )
        .unwrap();
    }
    let page = f
        .call(
            "snapshot.page",
            json!({"project":p,"collection":"transactions","limit":10}),
        )
        .unwrap();
    assert_eq!(page["items"].as_array().unwrap().len(), 1);
    let bytes = fs::read_to_string(
        f.vault
            .path()
            .join(".lapis/beancount/project-one/state.json"),
    )
    .unwrap();
    assert!(!bytes.contains("synthetic-secret"));
    assert!(bytes.contains("12.34"));
}

#[test]
fn native_trust_module_and_project_admission_cannot_be_supplied_by_the_guest() {
    let f = Fixture::new(false);
    assert!(
        f.call(
            "credential.set",
            json!({"project":f.project(),"source":"bank-one","value":"synthetic-secret"})
        )
        .is_err()
    );
    let f = Fixture::new(true);
    assert!(
        f.call(
            "accounts.discover",
            json!({"project":{"id":"escape","entry":"../main.beancount"},"source":"bank-one"})
        )
        .is_err()
    );
    assert!(
        f.call(
            "accounts.discover",
            json!({"project":f.project(),"source":"bank-one","module":"guest source"})
        )
        .is_err()
    );
    fs::write(
        f.vault
            .path()
            .join(".lapis/plugins/beancount/native/lunchflow.mjs"),
        "export function run(){return []}",
    )
    .unwrap();
    assert!(
        f.call(
            "credential.status",
            json!({"project":f.project(),"source":"bank-one"})
        )
        .is_err()
    );
}

#[test]
fn credentials_are_isolated_by_project_source_and_vault_and_delete_is_write_only() {
    let f = Fixture::new(true);
    f.credential();
    for (project, source) in [
        (
            json!({"id":"another-project","entry":"main.beancount"}),
            "bank-one",
        ),
        (f.project(), "bank-two"),
    ] {
        assert_eq!(
            f.call(
                "credential.status",
                json!({"project":project,"source":source})
            )
            .unwrap(),
            json!({"configured":false})
        );
    }
    let g = Fixture::with_custody(true, Arc::new(|| {}), f.scopes.clone());
    assert_eq!(
        g.call(
            "credential.status",
            json!({"project":g.project(),"source":"bank-one"})
        )
        .unwrap(),
        json!({"configured":false})
    );
    assert_eq!(
        f.call(
            "credential.set",
            json!({"project":f.project(),"source":"bank-one","value":null})
        )
        .unwrap(),
        json!({"configured":false})
    );
    assert!(
        f.call(
            "accounts.discover",
            json!({"project":f.project(),"source":"bank-one"})
        )
        .is_err()
    );
    for source in ["", "bank:one", "../bank"] {
        assert!(
            f.call(
                "credential.status",
                json!({"project":f.project(),"source":source})
            )
            .is_err()
        );
    }
}

#[test]
fn pages_are_version_bound_and_reject_bad_limits_and_cursors_without_mutation() {
    let f = Fixture::new(true);
    f.configure("bank-one");
    f.configure("bank-two");
    let input = json!({"project":f.project(),"collection":"connections","limit":1});
    let first = f.call("snapshot.page", input.clone()).unwrap();
    let second = f.call("snapshot.page",json!({"project":f.project(),"collection":"connections","limit":1,"cursor":first["next"]})).unwrap();
    assert!(valid_service_value(&first));
    assert!(valid_service_value(&second));
    assert_eq!(first["total"], 2);
    assert_ne!(first["items"][0]["id"], second["items"][0]["id"]);
    assert!(second["next"].is_null());
    let before = f.records();
    for extra in [
        json!({"limit":0}),
        json!({"limit":101}),
        json!({"cursor":"bad"}),
        json!({"cursor":format!("{}:999",first["version"].as_str().unwrap())}),
    ] {
        let mut request = input.clone();
        request
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        assert!(f.call("snapshot.page", request).is_err());
    }
    assert_eq!(before, f.records());
    f.configure("bank-three");
    assert!(
        f.call(
            "snapshot.page",
            json!({"project":f.project(),"collection":"connections","cursor":first["next"]})
        )
        .is_err()
    );
}

#[test]
fn policy_revocation_during_provider_work_refuses_records_and_checkpoint() {
    let path = Arc::new(Mutex::new(None::<std::path::PathBuf>));
    let target = path.clone();
    let f = Fixture::with_hook(
        true,
        Arc::new(move || {
            fs::write(target.lock().unwrap().as_ref().unwrap(), "[]").unwrap();
        }),
    );
    *path.lock().unwrap() = Some(f.vault.path().join(".lapis/community-plugins.json"));
    f.credential();
    f.configure("bank-one");
    assert!(
        f.call(
            "account.sync",
            json!({"project":f.project(),"source":"bank-one","account":"one"})
        )
        .is_err()
    );
    let bytes = f.records().to_string();
    assert!(!bytes.contains("12.34"));
    assert!(!bytes.contains("lastSyncedAt"));
    assert!(bytes.contains("failed"));
}

#[test]
fn closing_observer_fences_reply_but_does_not_cancel_or_replay_accepted_sync() {
    let (started_tx, started_rx) = mpsc::channel();
    let (finish_tx, finish_rx) = mpsc::channel();
    let finish_rx = Mutex::new(finish_rx);
    let f = Fixture::with_hook(
        true,
        Arc::new(move || {
            started_tx.send(()).unwrap();
            finish_rx
                .lock()
                .unwrap()
                .recv_timeout(Duration::from_secs(20))
                .unwrap();
        }),
    );
    f.credential();
    f.configure("bank-one");
    std::thread::scope(|s| {
        let call = s.spawn(|| {
            f.call(
                "account.sync",
                json!({"project":f.project(),"source":"bank-one","account":"one"}),
            )
        });
        started_rx.recv_timeout(Duration::from_secs(20)).unwrap();
        f.client
            .plugin_services(PluginServiceCommand::Close { lease: f.lease }, &f.registry)
            .unwrap();
        finish_tx.send(()).unwrap();
        assert!(call.join().unwrap().is_err());
    });
    let lease = match f
        .client
        .plugin_services(
            PluginServiceCommand::Open {
                plugin: "beancount".into(),
            },
            &f.registry,
        )
        .unwrap()
    {
        PluginServiceReply::Opened { lease } => lease,
        _ => panic!("Expected lease"),
    };
    let read = f
        .client
        .plugin_services(
            PluginServiceCommand::Call {
                lease,
                request: PluginServiceCall {
                    service: "beancount".into(),
                    version: 1,
                    operation: "snapshot.page".into(),
                    input: json!({"project":f.project(),"collection":"operations"}),
                },
            },
            &f.registry,
        )
        .unwrap();
    match read {
        PluginServiceReply::Value { value } => {
            assert_eq!(value["total"], 1);
            assert_eq!(value["items"][0]["value"]["status"], "completed");
        }
        _ => panic!("Expected page"),
    }
    assert!(started_rx.try_recv().is_err());
}

#[test]
fn safe_mode_disable_and_revoked_installation_refuse_native_operations() {
    let f = Fixture::new(true);
    f.client
        .plugin_jobs(JobCommand::Fence {
            trusted: true,
            safe_mode: true,
        })
        .unwrap();
    assert!(
        f.call(
            "credential.status",
            json!({"project":f.project(),"source":"bank-one"})
        )
        .is_err()
    );
    f.client
        .plugin_jobs(JobCommand::Fence {
            trusted: true,
            safe_mode: false,
        })
        .unwrap();
    fs::write(
        f.vault.path().join(".lapis/core-plugins.json"),
        "{\"disabled\":[\"beancount\"]}",
    )
    .unwrap();
    assert!(
        f.call(
            "credential.status",
            json!({"project":f.project(),"source":"bank-one"})
        )
        .is_err()
    );
    fs::write(f.vault.path().join(".lapis/core-plugins.json"), "[]").unwrap();
    let path = f.vault.path().join(".lapis/installed-plugins.json");
    let mut installed: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    installed["plugins"]["beancount"]["revoked"] = json!({"reason":"test"});
    fs::write(path, installed.to_string()).unwrap();
    assert!(
        f.call(
            "credential.status",
            json!({"project":f.project(),"source":"bank-one"})
        )
        .is_err()
    );
}

#[test]
fn cold_reopen_preserves_records_without_replaying_provider_work() {
    let mut f = Fixture::new(true);
    f.credential();
    f.configure("bank-one");
    f.call(
        "account.sync",
        json!({"project":f.project(),"source":"bank-one","account":"one"}),
    )
    .unwrap();
    let before = f.records();
    f.reopen();
    let page = f
        .call(
            "snapshot.page",
            json!({"project":f.project(),"collection":"transactions"}),
        )
        .unwrap();
    assert_eq!(page["total"], 1);
    assert_eq!(f.records(), before);
    assert_eq!(
        f.call(
            "credential.status",
            json!({"project":f.project(),"source":"bank-one"})
        )
        .unwrap(),
        json!({"configured":true})
    );
}

#[test]
fn oversized_record_fails_observation_without_changing_authoritative_bytes() {
    let f = Fixture::new(true);
    f.configure("bank-one");
    // Native owner creates a record that is valid on disk but too big for IPC.
    let root = lapis_app_core::vault::VaultRoot::open(f.vault.path()).unwrap();
    let mut store = lapis_app_core::beancount::BankRecordStore::open(
        &root,
        f.client.descriptor().vault_id,
        "project-one",
        "main.beancount",
    )
    .unwrap();
    let snapshot = store.read().unwrap().unwrap();
    let mut value = snapshot.value;
    value["transactions"]["large"] = json!({"source":"bank-one","account":"one","import_id":null,"record":{"raw":"x".repeat(1024*1024)},"normalization":{"ok":false}});
    store.replace(value, Some(&snapshot.version)).unwrap();
    drop(store);
    let before = f.records();
    assert!(
        f.call(
            "snapshot.page",
            json!({"project":f.project(),"collection":"transactions"})
        )
        .is_err()
    );
    assert_eq!(f.records(), before);
}

#[test]
fn optional_service_declaration_is_admitted_only_with_native_grants() {
    use sha2::{Digest, Sha256};
    let f = Fixture::new(true);
    let path = f
        .vault
        .path()
        .join(".lapis/plugins/beancount/manifest.json");
    let mut manifest: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    manifest["requiredCapabilities"] = json!([]);
    manifest["optionalCapabilities"] = json!(["plugin:services"]);
    let bytes = serde_json::to_vec(&manifest).unwrap();
    fs::write(&path, &bytes).unwrap();
    let inventory_path = f.vault.path().join(".lapis/installed-plugins.json");
    let mut inventory: Value = serde_json::from_slice(&fs::read(&inventory_path).unwrap()).unwrap();
    let file = inventory["plugins"]["beancount"]["files"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|file| file["path"] == "manifest.json")
        .unwrap();
    file["size"] = json!(bytes.len());
    file["sha256"] = json!(format!("{:x}", Sha256::digest(&bytes)));
    fs::write(inventory_path, inventory.to_string()).unwrap();
    assert_eq!(
        f.call(
            "credential.status",
            json!({"project":f.project(),"source":"bank-one"})
        )
        .unwrap(),
        json!({"configured":false})
    );
    let denied = lapis_app_core::services::plugin_services::PluginServiceRegistry::default();
    assert!(
        f.client
            .plugin_services(
                PluginServiceCommand::Open {
                    plugin: "beancount".into()
                },
                &denied
            )
            .is_err()
    );
}
