use lapis_app_core::{
    beancount::{BankConnection, BankProvider, BankRecordStore, BankSyncService},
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
    fail_at: usize,
}
impl BankProvider for Provider {
    fn execute(&self, request: &Value) -> Result<Value, String> {
        let call = self.calls.fetch_add(1, Ordering::SeqCst) + 1;
        if call == self.fail_at {
            return Err("private provider diagnostics".into());
        }
        Ok(
            json!({"records":[{"id":"t1","amount":call}],"transactions":[{"ok":true,"transaction":{"amount":call}}],"importIds":[format!("bank:{}:t1",request["accountId"].as_str().unwrap())],"checkpoint":{"lastSyncedAt":request["now"]}}),
        )
    }
}
fn fixture(
    fail_at: usize,
) -> (
    tempfile::TempDir,
    VaultRoot,
    Uuid,
    Arc<Provider>,
    BankSyncService,
) {
    let directory = tempfile::tempdir().unwrap();
    std::fs::write(
        directory.path().join("main.beancount"),
        "option \"title\" \"Bank\"\n",
    )
    .unwrap();
    let root = VaultRoot::open(directory.path()).unwrap();
    let vault = Uuid::new_v4();
    let provider = Arc::new(Provider {
        calls: AtomicUsize::new(0),
        fail_at,
    });
    let records = BankRecordStore::open(&root, vault, "ledger", "main.beancount").unwrap();
    let mut service = BankSyncService::open(records, provider.clone()).unwrap();
    let connection: BankConnection = serde_json::from_value(json!({"id":"bank","accounts":[{"id":"current","sourceAccount":"Assets:Current","defaultCurrency":"GBP"},{"id":"savings","sourceAccount":"Assets:Savings","defaultCurrency":"GBP"}],"config":{}})).unwrap();
    service.configure(connection).unwrap();
    (directory, root, vault, provider, service)
}
#[test]
fn source_batch_retains_timestamped_immutable_run_contents_across_later_sync_and_restart() {
    let (_dir, root, vault, provider, mut service) = fixture(0);
    let first = service.sync_source("bank").unwrap();
    let before = service.snapshot().unwrap();
    assert_eq!(before["batches"][0]["id"], first.to_string());
    assert_eq!(before["batches"][0]["status"], "completed");
    assert_eq!(before["batches"][0]["count"], 2);
    assert_eq!(before["operations"].as_array().unwrap().len(), 2);
    for operation in before["operations"].as_array().unwrap() {
        chrono::DateTime::parse_from_rfc3339(operation["started_at"].as_str().unwrap()).unwrap();
        chrono::DateTime::parse_from_rfc3339(operation["finished_at"].as_str().unwrap()).unwrap();
        assert_eq!(operation["transactions"].as_object().unwrap().len(), 1);
    }
    service.sync_source("bank").unwrap();
    let after = service.snapshot().unwrap();
    assert_eq!(provider.calls.load(Ordering::SeqCst), 4);
    assert_eq!(after["transactions"].as_object().unwrap().len(), 2);
    assert_eq!(after["operations"][0], before["operations"][0]);
    assert_eq!(after["operations"][1], before["operations"][1]);
    assert_eq!(after["batches"][0], before["batches"][0]);
    drop(service);
    let reopened = BankSyncService::open(
        BankRecordStore::open(&root, vault, "ledger", "main.beancount").unwrap(),
        provider.clone(),
    )
    .unwrap();
    assert_eq!(reopened.snapshot().unwrap(), after);
    assert_eq!(provider.calls.load(Ordering::SeqCst), 4);
}
#[test]
fn failed_source_batch_keeps_successful_account_history_and_categorical_failure() {
    let (_dir, _root, _vault, provider, mut service) = fixture(2);
    service.sync_source("bank").unwrap();
    let state = service.snapshot().unwrap();
    assert_eq!(state["batches"][0]["status"], "failed");
    assert_eq!(
        state["batches"][0]["operations"].as_array().unwrap().len(),
        2
    );
    assert_eq!(state["transactions"].as_object().unwrap().len(), 1);
    assert_eq!(state["operations"][0]["status"], "completed");
    assert_eq!(state["operations"][1]["status"], "failed");
    assert!(state["operations"][1].get("transactions").is_none());
    assert!(!state.to_string().contains("private provider"));
    assert_eq!(provider.calls.load(Ordering::SeqCst), 2);
}
#[test]
fn cold_recovery_marks_batches_interrupted_without_replaying_or_inventing_legacy_history() {
    let (_dir, root, vault, provider, service) = fixture(0);
    let mut state = service.snapshot().unwrap();
    let operation = Uuid::new_v4();
    state["operations"] = json!([{"id":operation,"source":"bank","account":"current","status":"completed","count":1}]);
    state["batches"] = json!([{"id":Uuid::new_v4(),"source":"bank","status":"running","started_at":"2026-12-03T00:00:00Z","finished_at":null,"operations":[],"count":0}]);
    drop(service);
    let mut records = BankRecordStore::open(&root, vault, "ledger", "main.beancount").unwrap();
    let version = records.read().unwrap().unwrap().version;
    records.replace(state, Some(&version)).unwrap();
    drop(records);
    let reopened = BankSyncService::open(
        BankRecordStore::open(&root, vault, "ledger", "main.beancount").unwrap(),
        provider.clone(),
    )
    .unwrap();
    let state = reopened.snapshot().unwrap();
    assert_eq!(state["batches"][0]["status"], "interrupted");
    assert!(state["operations"][0].get("transactions").is_none());
    assert_eq!(provider.calls.load(Ordering::SeqCst), 0);
}
