#![cfg(unix)]

#[path = "../src/database/lease.rs"]
mod lease;

use std::{fs::OpenOptions, os::unix::fs::OpenOptionsExt, path::PathBuf, time::SystemTime};

struct Cleanup(PathBuf);
impl Drop for Cleanup {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

#[test]
fn completed_database_owner_releases_lock_despite_an_inherited_descriptor() {
    let unique = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let path = Cleanup(std::env::temp_dir().join(format!(
        "lapis-database-lease-{}-{unique}",
        std::process::id()
    )));
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path.0)
        .unwrap();
    file.try_lock().unwrap();
    let owner = lease::Lease(file);
    // A concurrently spawning child can retain this same open-file description.
    let inherited = owner.0.try_clone().unwrap();
    let next = OpenOptions::new()
        .read(true)
        .write(true)
        .open(&path.0)
        .unwrap();
    assert!(
        next.try_lock().is_err(),
        "a live database owner must stay exclusive"
    );
    drop(owner);
    next.try_lock().expect("completed database teardown must release its lease even while an inherited descriptor remains open");
    assert!(inherited.metadata().unwrap().is_file());
}
