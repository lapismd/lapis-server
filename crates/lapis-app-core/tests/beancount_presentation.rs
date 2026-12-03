use lapis_app_core::{
    beancount::{BankConnection, BankProvider, BankRecordStore, BankSyncService},
    vault::VaultRoot,
};
use serde_json::{Value, json};
use std::sync::Arc;
use uuid::Uuid;

struct Provider;
impl BankProvider for Provider {
    fn execute(&self, request: &Value) -> Result<Value, String> {
        assert_eq!(request["sourceAccount"], "Assets:Current");
        assert_eq!(request["config"], json!({"lookbackDays":7}));
        assert!(request.get("presentation").is_none());
        Ok(
            json!({"records":[{"id":"t1"}],"transactions":[{"ok":true,"transaction":{"id":"t1"}}],"importIds":["bank:current:t1"],"checkpoint":{"lastSyncedAt":request["now"]}}),
        )
    }
}
fn connection() -> BankConnection {
    serde_json::from_value(json!({
        "id":"bank","accounts":[{"id":"current","sourceAccount":"Assets:Current","defaultCurrency":"GBP"}],
        "config":{"lookbackDays":7},
        "presentation":{"kind":"lunchflow","name":"Household bank","attributes":{"rules":[{"payee":"Shop","account":"Expenses:Food"}]},"accounts":{"current":{"name":"Current account","destinationPath":"imports/bank.beancount"}}}
    })).unwrap()
}
fn fixture() -> (tempfile::TempDir, VaultRoot, Uuid) {
    let directory = tempfile::tempdir().unwrap();
    std::fs::write(
        directory.path().join("main.beancount"),
        "option \"title\" \"Bank\"\n",
    )
    .unwrap();
    let root = VaultRoot::open(directory.path()).unwrap();
    (directory, root, Uuid::new_v4())
}
fn open(root: &VaultRoot, vault: Uuid) -> BankSyncService {
    BankSyncService::open(
        BankRecordStore::open(root, vault, "ledger", "main.beancount").unwrap(),
        Arc::new(Provider),
    )
    .unwrap()
}
#[test]
fn presentation_survives_cold_open_without_becoming_execution_settings() {
    let (_dir, root, vault) = fixture();
    let mut service = open(&root, vault);
    service
        .replace_connections(vec![connection()], "empty")
        .unwrap();
    service.sync("bank", "current").unwrap();
    let expected = service.snapshot().unwrap();
    drop(service);
    assert_eq!(open(&root, vault).snapshot().unwrap(), expected);
    assert_eq!(
        expected["connections"]["bank"]["presentation"]["name"],
        "Household bank"
    );
}
#[test]
fn replacement_is_atomic_and_preserves_removed_source_history() {
    let (_dir, root, vault) = fixture();
    let mut service = open(&root, vault);
    service.configure(connection()).unwrap();
    service.sync("bank", "current").unwrap();
    let before = service.snapshot().unwrap();
    let version = service.record_version().unwrap().to_owned();
    assert!(
        service
            .replace_connections(vec![connection(), connection()], &version)
            .is_err()
    );
    assert_eq!(service.snapshot().unwrap(), before);
    service.replace_connections(vec![], &version).unwrap();
    let after = service.snapshot().unwrap();
    assert_eq!(after["connections"], json!({}));
    for key in ["transactions", "checkpoints", "operations"] {
        assert_eq!(after[key], before[key]);
    }
    assert!(
        service
            .replace_connections(vec![connection()], &version)
            .is_err()
    );
    assert_eq!(service.snapshot().unwrap(), after);
}
#[test]
fn unsupported_providers_credentials_transport_and_foreign_accounts_refuse_without_writes() {
    let (_dir, root, vault) = fixture();
    let mut service = open(&root, vault);
    service.configure(connection()).unwrap();
    let before = service.snapshot().unwrap();
    for presentation in [
        json!({"kind":"monzo","name":"Other"}),
        json!({"kind":"starling","name":"Other"}),
        json!({"kind":"lunchflow","name":"Bank","secretRef":"raw"}),
        json!({"kind":"lunchflow","name":"Bank","attributes":{"endpoint":"https://example.com"}}),
        json!({"kind":"lunchflow","name":"Bank","attributes":{"rules":[{"apiKey":"raw"}]}}),
        json!({"kind":"lunchflow","name":"Bank","accounts":{"foreign":{"name":"Other"}}}),
    ] {
        let mut config = connection();
        config.presentation = Some(presentation);
        assert!(service.configure(config).is_err());
        assert_eq!(service.snapshot().unwrap(), before);
    }
}
#[test]
fn legacy_connection_configuration_remains_readable() {
    let (_dir, root, vault) = fixture();
    let mut service = open(&root, vault);
    let mut config = connection();
    config.presentation = None;
    service.configure(config).unwrap();
    let snapshot = service.snapshot().unwrap();
    assert!(
        snapshot["connections"]["bank"]
            .get("presentation")
            .is_none()
    );
    drop(service);
    assert_eq!(open(&root, vault).snapshot().unwrap(), snapshot);
}
