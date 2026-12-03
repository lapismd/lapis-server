use lapis_app_core::{
    beancount::{BankAccount, BankConnection, BankProvider, BankRecordStore, BankSyncService},
    vault::VaultRoot,
};
use serde_json::{Value, json};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
use uuid::Uuid;

struct Provider {
    calls: AtomicUsize,
    fail: bool,
}
impl BankProvider for Provider {
    fn execute(&self, request: &Value) -> Result<Value, String> {
        self.calls.fetch_add(1, Ordering::Relaxed);
        assert_eq!(request["sourceId"], "bank-one");
        assert_eq!(request["accountId"], "current");
        assert_eq!(request["sourceAccount"], "Assets:Bank");
        assert!(request.get("secret").is_none());
        if self.fail {
            return Err("private-provider-detail".into());
        }
        Ok(
            json!({"records":[{"id":"t1","amount":"-2.50"}],"transactions":[
            {"ok":true,"transaction":{"externalId":"t1","amount":"-2.50","status":"posted"}}
        ],"importIds":["bank-one:current:t1"],"checkpoint":{"lastSyncedAt":request["now"]}}),
        )
    }
}
fn fixture() -> (tempfile::TempDir, VaultRoot, Uuid) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("main.beancount"),
        "option \"title\" \"Bank\"\n",
    )
    .unwrap();
    let root = VaultRoot::open(dir.path()).unwrap();
    (dir, root, Uuid::new_v4())
}
fn connection() -> BankConnection {
    BankConnection {
        id: "bank-one".into(),
        accounts: vec![BankAccount {
            id: "current".into(),
            source_account: "Assets:Bank".into(),
            default_currency: Some("GBP".into()),
        }],
        config: json!({"lookbackDays":7}),
        presentation: None,
    }
}
#[test]
fn sync_is_atomic_deduplicated_and_survives_database_removal_and_restart() {
    let (dir, root, vault) = fixture();
    let provider = Arc::new(Provider {
        calls: AtomicUsize::new(0),
        fail: false,
    });
    let records = BankRecordStore::open(&root, vault, "ledger", "main.beancount").unwrap();
    let mut service = BankSyncService::open(records, provider.clone()).unwrap();
    service.configure(connection()).unwrap();
    service.sync("bank-one", "current").unwrap();
    service.sync("bank-one", "current").unwrap();
    assert_eq!(provider.calls.load(Ordering::Relaxed), 2);
    let state = service.snapshot().unwrap();
    assert_eq!(state["transactions"].as_object().unwrap().len(), 1);
    assert_eq!(state["operations"].as_array().unwrap().len(), 2);
    assert_eq!(state["operations"][0]["status"], "completed");
    assert_eq!(
        state["transactions"]
            .as_object()
            .unwrap()
            .values()
            .next()
            .unwrap()["record"]["amount"],
        "-2.50"
    );
    drop(service);
    let database = dir.path().join("derived.sqlite");
    std::fs::write(&database, "derived").unwrap();
    std::fs::remove_file(database).unwrap();
    let records = BankRecordStore::open(&root, vault, "ledger", "main.beancount").unwrap();
    let reopened = BankSyncService::open(records, provider).unwrap();
    assert_eq!(reopened.snapshot().unwrap(), state);
    assert_eq!(
        std::fs::read_to_string(dir.path().join("main.beancount")).unwrap(),
        "option \"title\" \"Bank\"\n"
    );
}
#[test]
fn failure_preserves_checkpoints_and_records_only_categorical_diagnostics() {
    let (_dir, root, vault) = fixture();
    let records = BankRecordStore::open(&root, vault, "ledger", "main.beancount").unwrap();
    let mut service = BankSyncService::open(
        records,
        Arc::new(Provider {
            calls: AtomicUsize::new(0),
            fail: true,
        }),
    )
    .unwrap();
    service.configure(connection()).unwrap();
    assert!(service.sync("bank-one", "current").is_err());
    let state = service.snapshot().unwrap();
    assert_eq!(state["operations"][0]["status"], "failed");
    assert!(state["checkpoints"].as_object().unwrap().is_empty());
    assert!(!state.to_string().contains("private-provider-detail"));
    assert!(service.sync("bank-one", "other").is_err());
}
#[test]
fn interrupted_operations_are_exposed_without_automatic_provider_replay() {
    let (_dir, root, vault) = fixture();
    let mut records = BankRecordStore::open(&root, vault, "ledger", "main.beancount").unwrap();
    records.replace(json!({"version":1,"connections":{},"transactions":{},"checkpoints":{},"operations":[
        {"id":Uuid::new_v4(),"source":"bank-one","account":"current","status":"running","count":0}
    ]}),None).unwrap();
    drop(records);
    let provider = Arc::new(Provider {
        calls: AtomicUsize::new(0),
        fail: false,
    });
    let records = BankRecordStore::open(&root, vault, "ledger", "main.beancount").unwrap();
    let service = BankSyncService::open(records, provider.clone()).unwrap();
    assert_eq!(
        service.snapshot().unwrap()["operations"][0]["status"],
        "interrupted"
    );
    assert_eq!(provider.calls.load(Ordering::Relaxed), 0);
}

struct Malformed;
impl BankProvider for Malformed {
    fn execute(&self, request: &Value) -> Result<Value, String> {
        Ok(
            json!({"records":[{"id":"bad"}],"transactions":[],"importIds":[],"checkpoint":{"lastSyncedAt":request["now"]}}),
        )
    }
}
#[test]
fn malformed_results_cannot_partially_advance_records_or_checkpoint() {
    let (_dir, root, vault) = fixture();
    let records = BankRecordStore::open(&root, vault, "ledger", "main.beancount").unwrap();
    let mut service = BankSyncService::open(records, Arc::new(Malformed)).unwrap();
    service.configure(connection()).unwrap();
    assert!(service.sync("bank-one", "current").is_err());
    let state = service.snapshot().unwrap();
    assert!(state["transactions"].as_object().unwrap().is_empty());
    assert!(state["checkpoints"].as_object().unwrap().is_empty());
    assert_eq!(state["operations"][0]["status"], "failed");
}
#[test]
fn external_edits_and_transport_overrides_refuse_before_network() {
    let (dir, root, vault) = fixture();
    let provider = Arc::new(Provider {
        calls: AtomicUsize::new(0),
        fail: false,
    });
    let records = BankRecordStore::open(&root, vault, "ledger", "main.beancount").unwrap();
    let mut service = BankSyncService::open(records, provider.clone()).unwrap();
    let mut bad = connection();
    bad.config = json!({"baseUrl":"https://evil.test"});
    assert!(service.configure(bad).is_err());
    service.configure(connection()).unwrap();
    let path = dir.path().join(".lapis/beancount/ledger/state.json");
    let mut envelope: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    envelope["value"]["connections"]["bank-one"]["config"] = json!({"lookbackDays":8});
    let changed = serde_json::to_vec(&envelope).unwrap();
    std::fs::write(&path, &changed).unwrap();
    assert!(service.sync("bank-one", "current").is_err());
    assert_eq!(provider.calls.load(Ordering::Relaxed), 0);
    assert_eq!(std::fs::read(path).unwrap(), changed);
}
