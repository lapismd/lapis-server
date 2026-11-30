use lapis_app_core::{beancount::BankRecordStore, vault::VaultRoot};
use serde_json::json;
use std::{fs, io};
use tempfile::TempDir;
use uuid::Uuid;

fn vault() -> TempDir {
    let dir = TempDir::new().unwrap();
    fs::write(
        dir.path().join("main.beancount"),
        "2026-01-01 open Assets:Bank GBP\n",
    )
    .unwrap();
    dir
}
fn open(dir: &TempDir, id: Uuid) -> BankRecordStore {
    BankRecordStore::open(
        &VaultRoot::open(dir.path()).unwrap(),
        id,
        "project-1",
        "main.beancount",
    )
    .unwrap()
}

#[test]
fn records_survive_restart_and_database_removal() {
    let dir = vault();
    let id = Uuid::new_v4();
    let mut store = open(&dir, id);
    assert!(store.read().unwrap().is_none());
    let state = json!({"checkpoints":{"lunchflow":"cursor-1"},"transactions":[{"id":"bank-1"}],"reviews":{"bank-1":"accepted"}});
    let first = store.replace(state.clone(), None).unwrap();
    fs::write(dir.path().join("derived.db"), "disposable").unwrap();
    drop(store);
    fs::remove_file(dir.path().join("derived.db")).unwrap();
    let second = open(&dir, id).read().unwrap().unwrap();
    assert_eq!(second, first);
    assert_eq!(second.value, state);
}
#[test]
fn stale_tokens_and_external_edits_never_replace_records() {
    let dir = vault();
    let mut store = open(&dir, Uuid::new_v4());
    let a = store.replace(json!({"cursor":1}), None).unwrap();
    let b = store
        .replace(json!({"cursor":2}), Some(&a.version))
        .unwrap();
    assert!(
        store
            .replace(json!({"cursor":3}), Some(&a.version))
            .is_err()
    );
    assert!(store.replace(json!({"cursor":3}), None).is_err());
    assert_eq!(store.read().unwrap().unwrap(), b);
    let path = dir.path().join(".lapis/beancount/project-1/state.json");
    let mut contents: serde_json::Value =
        serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    contents["value"] = json!({"cursor":4});
    fs::write(path, serde_json::to_vec(&contents).unwrap()).unwrap();
    assert!(
        store
            .replace(json!({"cursor":5}), Some(&b.version))
            .is_err()
    );
    assert_eq!(store.read().unwrap().unwrap().value, json!({"cursor":4}));
}
#[test]
fn only_one_native_owner_can_hold_the_project() {
    let dir = vault();
    let id = Uuid::new_v4();
    let owner = open(&dir, id);
    assert!(
        BankRecordStore::open(
            &VaultRoot::open(dir.path()).unwrap(),
            id,
            "project-1",
            "main.beancount"
        )
        .is_err()
    );
    drop(owner);
    assert!(open(&dir, id).read().unwrap().is_none());
}
#[test]
fn copied_records_cannot_change_vault_project_or_entry_identity() {
    let a = vault();
    let id = Uuid::new_v4();
    let mut owner = open(&a, id);
    owner.replace(json!({"reviews":{}}), None).unwrap();
    drop(owner);
    assert!(
        BankRecordStore::open(
            &VaultRoot::open(a.path()).unwrap(),
            Uuid::new_v4(),
            "project-1",
            "main.beancount"
        )
        .is_err()
    );
    let b = vault();
    let b_root = VaultRoot::open(b.path()).unwrap();
    drop(BankRecordStore::open(&b_root, id, "project-2", "main.beancount").unwrap());
    fs::copy(
        a.path().join(".lapis/beancount/project-1/state.json"),
        b.path().join(".lapis/beancount/project-2/state.json"),
    )
    .unwrap();
    assert!(BankRecordStore::open(&b_root, id, "project-2", "main.beancount").is_err());
    fs::write(a.path().join("other.beancount"), "").unwrap();
    assert!(
        BankRecordStore::open(
            &VaultRoot::open(a.path()).unwrap(),
            id,
            "project-1",
            "other.beancount"
        )
        .is_err()
    );
}
#[test]
fn path_escapes_and_non_ledger_projects_fail_before_creating_storage() {
    let dir = vault();
    let root = VaultRoot::open(dir.path()).unwrap();
    let id = Uuid::new_v4();
    for project in ["", "../outside", "a/b", ".", "a:b"] {
        assert!(BankRecordStore::open(&root, id, project, "main.beancount").is_err());
    }
    for entry in [
        "../outside.beancount",
        "/main.beancount",
        ".lapis/key.beancount",
        "missing.beancount",
        "main.txt",
    ] {
        assert!(BankRecordStore::open(&root, id, "project-1", entry).is_err());
    }
    assert!(!dir.path().join(".lapis").exists());
}
#[test]
fn replaced_lock_or_root_revokes_the_old_owner() {
    let parent = TempDir::new().unwrap();
    let path = parent.path().join("vault");
    fs::create_dir(&path).unwrap();
    fs::write(path.join("main.beancount"), "").unwrap();
    let root = VaultRoot::open(&path).unwrap();
    let mut store =
        BankRecordStore::open(&root, Uuid::new_v4(), "project-1", "main.beancount").unwrap();
    let lock = path.join(".lapis/beancount/project-1/.owner.lock");
    fs::remove_file(&lock).unwrap();
    fs::write(&lock, "").unwrap();
    assert!(store.replace(json!({}), None).is_err());
    drop(store);
    let mut store =
        BankRecordStore::open(&root, Uuid::new_v4(), "project-2", "main.beancount").unwrap();
    fs::rename(&path, parent.path().join("old")).unwrap();
    fs::create_dir(&path).unwrap();
    assert!(store.replace(json!({}), None).is_err());
    assert!(
        !parent
            .path()
            .join("old/.lapis/beancount/project-2/state.json")
            .exists()
    );
}
#[test]
fn corrupt_or_oversized_state_is_never_reset_silently() {
    let dir = vault();
    let id = Uuid::new_v4();
    let mut store = open(&dir, id);
    let before = store.replace(json!({"cursor":1}), None).unwrap();
    assert!(
        store
            .replace(
                json!({"data":"x".repeat(32*1024*1024)}),
                Some(&before.version)
            )
            .is_err()
    );
    assert_eq!(store.read().unwrap().unwrap(), before);
    let path = dir.path().join(".lapis/beancount/project-1/state.json");
    fs::write(&path, b"not json").unwrap();
    assert_eq!(store.read().unwrap_err().kind(), io::ErrorKind::InvalidData);
    assert!(store.replace(json!({}), Some(&before.version)).is_err());
    assert_eq!(fs::read(&path).unwrap(), b"not json");
}
#[cfg(unix)]
#[test]
fn symlinks_cannot_redirect_bank_records_outside_the_vault() {
    use std::os::unix::fs::symlink;
    let dir = vault();
    let outside = TempDir::new().unwrap();
    let id = Uuid::new_v4();
    symlink(outside.path(), dir.path().join(".lapis")).unwrap();
    assert!(
        BankRecordStore::open(
            &VaultRoot::open(dir.path()).unwrap(),
            id,
            "project-1",
            "main.beancount"
        )
        .is_err()
    );
    assert_eq!(fs::read_dir(outside.path()).unwrap().count(), 0);
    fs::remove_file(dir.path().join(".lapis")).unwrap();
    let mut store = open(&dir, id);
    let target = outside.path().join("state.json");
    fs::write(&target, "untouched").unwrap();
    symlink(
        &target,
        dir.path().join(".lapis/beancount/project-1/state.json"),
    )
    .unwrap();
    assert!(store.replace(json!({}), None).is_err());
    assert_eq!(fs::read_to_string(target).unwrap(), "untouched");
}

#[test]
fn unknown_schemas_and_non_object_values_preserve_records() {
    let dir = vault();
    let id = Uuid::new_v4();
    let mut store = open(&dir, id);
    let before = store.replace(json!({"cursor":1}), None).unwrap();
    assert!(store.replace(json!([]), Some(&before.version)).is_err());
    assert_eq!(store.read().unwrap().unwrap(), before);
    let path = dir.path().join(".lapis/beancount/project-1/state.json");
    let mut raw: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    raw["schema"] = json!(2);
    fs::write(&path, serde_json::to_vec(&raw).unwrap()).unwrap();
    assert!(store.read().is_err());
    assert!(store.replace(json!({}), Some(&before.version)).is_err());
    drop(store);
    assert!(
        BankRecordStore::open(
            &VaultRoot::open(dir.path()).unwrap(),
            id,
            "project-1",
            "main.beancount"
        )
        .is_err()
    );
}
#[test]
fn replaced_record_directory_revokes_reads_and_writes() {
    let dir = vault();
    let mut store = open(&dir, Uuid::new_v4());
    store.replace(json!({"cursor":1}), None).unwrap();
    let project = dir.path().join(".lapis/beancount/project-1");
    fs::rename(&project, dir.path().join(".lapis/beancount/old")).unwrap();
    fs::create_dir(&project).unwrap();
    assert!(store.read().is_err());
    assert!(store.replace(json!({}), None).is_err());
    assert!(!project.join("state.json").exists());
}
