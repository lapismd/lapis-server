//! Declarative plugin triggers over sidecar JSON files (SRV-WFL-028 to SRV-WFL-030).
//!
//! The observer watches the files the registered declarations name, seeds each
//! file's baseline silently, and compares a changed file with its baseline by
//! the declaration's closed difference rule. It never runs plugin code.
mod declared;
mod fire;
mod observer;
mod scan;
mod walk;

use std::sync::Arc;
use std::sync::atomic::Ordering;

use super::core::Core;

pub(super) use declared::{Declared, from_wire, to_wire};
use observer::Observer;

/// Polls until the task is aborted at vault close.
pub(super) async fn serve(core: Arc<Core>) {
    let mut observer = Observer::new(core.clone());
    let mut interval = tokio::time::interval(core.plugin_poll);
    loop {
        observer.tick();
        core.plugin_ready.store(true, Ordering::Release);
        interval.tick().await;
    }
}
