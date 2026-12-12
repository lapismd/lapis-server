//! Finds the files a trigger's glob watches (SRV-WFL-029).
use lapis_workflow_core::plugin::SourceGlob;

use crate::vault::VaultRoot;

/// Most files one trigger watches.
pub(super) const MAX_FILES: usize = 1000;
/// Most directory entries one walk may look at.
const MAX_VISITED: usize = 5000;

/// One watched file as the last walk saw it.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Found {
    pub path: String,
    pub size: u64,
    pub mtime_ms: f64,
}

/// Walks from the glob's literal prefix, never entering a hidden folder below it.
pub(super) fn find(root: &VaultRoot, glob: &SourceGlob) -> Vec<Found> {
    let mut found = Vec::new();
    let mut visited = 0usize;
    let mut stack = vec![(glob.prefix().to_string(), 0usize)];
    while let Some((directory, depth)) = stack.pop() {
        let Ok(listing) = root.list(&directory) else {
            continue;
        };
        let join = |name: &str| {
            if directory.is_empty() {
                name.to_string()
            } else {
                format!("{directory}/{name}")
            }
        };
        visited += listing.folders.len();
        for name in &listing.files {
            visited += 1;
            let path = join(name);
            if visited > MAX_VISITED || found.len() >= MAX_FILES {
                return found;
            }
            if !glob.is_match(&path) {
                continue;
            }
            if let Ok(Some(stat)) = root.stat(&path) {
                found.push(Found {
                    path,
                    size: stat.size,
                    mtime_ms: stat.mtime,
                });
            }
        }
        if depth + 1 >= glob.depth() {
            continue;
        }
        for name in listing.folders.iter().filter(|name| !name.starts_with('.')) {
            stack.push((join(name), depth + 1));
        }
    }
    found.sort_by(|a, b| a.path.cmp(&b.path));
    found
}
