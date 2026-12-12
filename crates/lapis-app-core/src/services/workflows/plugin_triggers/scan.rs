//! One scan of a trigger's files against their baselines (LN-PLUG-180).
use std::collections::HashSet;
use std::time::{SystemTime, UNIX_EPOCH};

use lapis_plugin_services::markdown::content_hash;
use lapis_workflow_core::plugin::{Rule, TriggerDeclaration, diff};
use serde_json::Value;

use super::fire::Attribution;
use super::observer::{Baseline, Key, Observer};
use super::walk::{Found, find};

/// Largest sidecar document read; larger files are a trigger error.
const MAX_BYTES: u64 = 1024 * 1024;
/// A file modified this recently is read again even when its stat is unchanged.
const RACY_MS: f64 = 2000.0;

fn now_ms() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |elapsed| elapsed.as_millis() as f64)
}

/// A file read from the vault: its hash, and its document when it parsed.
struct Read {
    hash: String,
    doc: Result<Value, String>,
}

fn baseline(found: &Found, read: Read) -> Baseline {
    Baseline {
        hash: read.hash,
        doc: read.doc.ok(),
        size: found.size,
        mtime_ms: found.mtime_ms,
    }
}

impl Observer {
    fn read(&self, found: &Found) -> Result<Read, String> {
        if found.size > MAX_BYTES {
            return Err(format!("the file is larger than {MAX_BYTES} bytes"));
        }
        let text = self
            .core
            .root
            .read_text(&found.path)
            .map_err(|error| format!("the file could not be read: {error}"))?;
        Ok(Read {
            hash: content_hash(&text),
            doc: serde_json::from_str(&text).map_err(|error| format!("invalid JSON: {error}")),
        })
    }

    /// Compares every file of one trigger with its baseline.
    pub(super) fn scan(&mut self, index: usize) {
        let declaration = self.watches[index].declaration.clone();
        let files = find(&self.core.root, &self.watches[index].glob);
        let id = declaration.id.clone();
        let seeding = self.seeding.contains(&id);
        let present: HashSet<&str> = files.iter().map(|file| file.path.as_str()).collect();
        let gone: Vec<Key> = self
            .baselines
            .keys()
            .filter(|(trigger, path)| *trigger == id && !present.contains(path.as_str()))
            .cloned()
            .collect();
        let mut vanished: Vec<(Key, Baseline)> = gone
            .into_iter()
            .filter_map(|key| self.baselines.remove(&key).map(|b| (key, b)))
            .collect();
        for file in &files {
            let key = (id.clone(), file.path.clone());
            self.visit(&declaration, file, key, seeding, &mut vanished);
        }
        // A file that vanished and was not renamed is compared with an empty
        // document, so a removal rule raises one occurrence per prior item.
        for (key, old) in vanished {
            self.pending.remove(&key);
            self.failed.remove(&key);
            if let Some(previous) = old.doc {
                self.compare(
                    &declaration,
                    &key.1,
                    Some(&previous),
                    &serde_json::json!({}),
                    &Attribution::default(),
                );
            }
        }
        self.seen.insert(id, files);
    }

    fn visit(
        &mut self,
        declaration: &TriggerDeclaration,
        file: &Found,
        key: Key,
        seeding: bool,
        vanished: &mut Vec<(Key, Baseline)>,
    ) {
        let known = self.baselines.get(&key).cloned();
        if let Some(known) = &known
            && known.size == file.size
            && known.mtime_ms == file.mtime_ms
            && now_ms() - file.mtime_ms > RACY_MS
        {
            return;
        }
        let read = match self.read(file) {
            Ok(read) => read,
            Err(message) => {
                self.fail(declaration, &key, &message, &message);
                return;
            }
        };
        if let Some(known) = known.as_ref().filter(|known| known.hash == read.hash) {
            let doc = known.doc.clone();
            self.pending.remove(&key);
            self.baselines.insert(
                key,
                Baseline {
                    doc,
                    ..baseline(file, read)
                },
            );
            return;
        }
        if self.failed.get(&key) == Some(&read.hash) {
            return;
        }
        if seeding {
            self.pending.remove(&key);
            if let Err(message) = &read.doc {
                self.fail(declaration, &key, message, &read.hash);
            }
            self.baselines.insert(key, baseline(file, read));
            return;
        }
        // A file that appeared with exactly the content of one that vanished moved.
        if known.is_none()
            && let Some(at) = vanished.iter().position(|(_, old)| old.hash == read.hash)
        {
            let (_, old) = vanished.remove(at);
            let (size, mtime_ms) = (file.size, file.mtime_ms);
            self.baselines.insert(
                key,
                Baseline {
                    size,
                    mtime_ms,
                    ..old
                },
            );
            return;
        }
        // Settle: act on content only once it is seen on two consecutive scans.
        if self.pending.get(&key) != Some(&read.hash) {
            self.first_seen
                .insert(key.clone(), std::time::Instant::now());
            self.pending.insert(key, read.hash);
            return;
        }
        self.pending.remove(&key);
        self.changed(declaration, file, key, read);
    }

    fn changed(&mut self, declaration: &TriggerDeclaration, file: &Found, key: Key, read: Read) {
        let exact = self.core.own_writes.take(&file.path, &read.hash);
        let seen = self
            .first_seen
            .remove(&key)
            .unwrap_or_else(std::time::Instant::now);
        let own = Attribution {
            exact,
            windows: self.core.windows.overlapping(seen),
        };
        let document = match &read.doc {
            Ok(document) => document.clone(),
            Err(message) => {
                // The baseline is kept so a repaired file is compared with what was seen.
                self.fail(declaration, &key, message, &read.hash);
                return;
            }
        };
        let previous = self.baselines.get(&key).and_then(|b| b.doc.clone());
        self.failed.remove(&key);
        self.baselines.insert(key, baseline(file, read));
        self.compare(declaration, &file.path, previous.as_ref(), &document, &own);
    }

    /// Applies the rule and raises each occurrence. A removal reads `$doc` and
    /// `$item` from the previous document, the only one that holds the item.
    fn compare(
        &self,
        declaration: &TriggerDeclaration,
        path: &str,
        previous: Option<&Value>,
        current: &Value,
        own: &Attribution,
    ) {
        let found = diff(&declaration.rule, previous, current);
        for message in found.errors.iter().take(5) {
            self.record_error(declaration, path, message);
        }
        let document = match (&declaration.rule, previous) {
            (Rule::ArrayItemRemoved { .. }, Some(previous)) => previous,
            _ => current,
        };
        for item in &found.occurrences {
            self.raise(declaration, path, item, document, own);
        }
    }

    fn fail(&mut self, declaration: &TriggerDeclaration, key: &Key, message: &str, marker: &str) {
        if self.failed.get(key).map(String::as_str) == Some(marker) {
            return;
        }
        self.failed.insert(key.clone(), marker.to_string());
        self.record_error(declaration, &key.1, message);
    }
}
