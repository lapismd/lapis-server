//! The vault-relative sidecar glob a trigger watches (LN-PLUG-177).

use globset::{GlobBuilder, GlobMatcher};

use super::MAX_GLOB_BYTES;

/// Deepest directory level a `**` glob is walked.
const MAX_WALK_DEPTH: usize = 8;

/// A validated glob plus the directory it is walked from.
#[derive(Debug, Clone)]
pub struct SourceGlob {
    matcher: GlobMatcher,
    namespace: String,
    prefix: String,
    depth: usize,
}

fn has_meta(segment: &str) -> bool {
    segment.contains(['*', '?', '[', ']', '{', '}'])
}

/// Checks the text rules; hidden segments are limited to `.lapis/<namespace>/`.
fn check(glob: &str, namespace: &str) -> Result<Vec<String>, String> {
    if glob.is_empty() || glob.len() > MAX_GLOB_BYTES {
        return Err(format!("`source.glob` must be 1 to {MAX_GLOB_BYTES} bytes"));
    }
    if glob.starts_with('/') || glob.contains("..") || glob.contains(['\\', ':']) {
        return Err("`source.glob` must be vault-relative without `..`, `\\` or `:`".into());
    }
    if glob.chars().any(char::is_control) {
        return Err("`source.glob` must not contain control characters".into());
    }
    let mut braces = 0usize;
    for character in glob.chars() {
        match character {
            '{' => braces += 1,
            '}' => braces = braces.saturating_sub(1),
            '/' if braces > 0 => {
                return Err("`source.glob` alternatives must not contain `/`".into());
            }
            _ => {}
        }
    }
    let segments: Vec<String> = glob.split('/').map(str::to_string).collect();
    if segments.iter().any(String::is_empty) {
        return Err("`source.glob` must not contain empty segments".into());
    }
    let last = segments.last().map_or("", String::as_str);
    if !last.ends_with(".json") || last == "**" {
        return Err("the final segment of `source.glob` must end in `.json`".into());
    }
    let own = segments[0] == ".lapis" && segments.get(1).is_some_and(|ns| ns == namespace);
    for (index, segment) in segments.iter().enumerate() {
        if segment.starts_with('.') && !(index == 0 && own) {
            return Err(format!(
                "`source.glob` may reach a hidden path only under `.lapis/{namespace}/`"
            ));
        }
    }
    Ok(segments)
}

impl SourceGlob {
    pub fn new(glob: &str, namespace: &str) -> Result<Self, String> {
        let segments = check(glob, namespace)?;
        let matcher = GlobBuilder::new(glob)
            .literal_separator(true)
            .build()
            .map_err(|error| format!("`source.glob` is not a valid glob: {error}"))?
            .compile_matcher();
        let fixed = segments[..segments.len() - 1]
            .iter()
            .take_while(|segment| !has_meta(segment))
            .count();
        let depth = if glob.contains("**") {
            MAX_WALK_DEPTH
        } else {
            segments.len() - fixed
        };
        Ok(Self {
            matcher,
            namespace: namespace.to_string(),
            prefix: segments[..fixed].join("/"),
            depth: depth.min(MAX_WALK_DEPTH),
        })
    }

    /// Whether `path` is watched: it matches and reaches no other hidden path.
    pub fn is_match(&self, path: &str) -> bool {
        if !self.matcher.is_match(path) {
            return false;
        }
        let segments: Vec<&str> = path.split('/').collect();
        let own = segments.first() == Some(&".lapis")
            && segments.get(1) == Some(&self.namespace.as_str());
        let from = if own { 2 } else { 0 };
        !segments[from..]
            .iter()
            .any(|segment| segment.starts_with('.'))
    }

    /// Directory the walk starts from; empty for the vault root.
    pub fn prefix(&self) -> &str {
        &self.prefix
    }

    /// Directory levels to descend below [`SourceGlob::prefix`], plus one for the files.
    pub fn depth(&self) -> usize {
        self.depth
    }
}
