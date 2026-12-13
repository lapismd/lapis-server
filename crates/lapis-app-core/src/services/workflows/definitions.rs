//! Reads workflow definitions from the vault (SRV-WFL-008).
use std::collections::BTreeSet;

use lapis_workflow_core::definition::{Definition, check_plugins, parse_definition};
use lapis_workflow_core::plugin::{ActionRegistry, Registry};

use super::super::Result;
use crate::vault::VaultRoot;

pub(super) const DIRECTORY: &str = ".lapis/workflows";

pub(super) struct Loaded {
    pub path: String,
    /// The definition's name, or the file name when it did not parse.
    pub name: String,
    pub definition: std::result::Result<Definition, String>,
    /// The approval fingerprint, covering each plugin action's resolved operation.
    pub fingerprint: Option<String>,
}

/// Every `.yml`/`.yaml` file, sorted by name. A bad file never hides the others.
/// A trigger or action the host does not know is a problem with the file.
pub(super) fn load(
    root: &VaultRoot,
    plugins: &Registry,
    actions: &ActionRegistry,
) -> Result<Vec<Loaded>> {
    let listing = match root.list(DIRECTORY) {
        Ok(listing) => listing,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error.into()),
    };
    let mut seen = BTreeSet::new();
    let mut loaded = Vec::new();
    for file in listing.files {
        if !(file.ends_with(".yml") || file.ends_with(".yaml")) {
            continue;
        }
        let path = format!("{DIRECTORY}/{file}");
        let parsed = match root.read_text(&path) {
            Ok(text) => parse_definition(&text)
                .map_err(|error| error.to_string())
                .and_then(|definition| {
                    check_plugins(&definition, plugins, actions)?;
                    Ok(definition)
                }),
            Err(_) => Err("the file could not be read as text".to_string()),
        };
        let (name, definition) = match parsed {
            Ok(definition) if !seen.insert(definition.name.clone()) => (
                file.clone(),
                Err(format!(
                    "another file already defines `{}`",
                    definition.name
                )),
            ),
            Ok(definition) => (definition.name.clone(), Ok(definition)),
            Err(problem) => (file.clone(), Err(problem)),
        };
        let fingerprint = definition.as_ref().ok().map(|definition| {
            definition.fingerprint_with(&|id| actions.get(id).map(|resolved| resolved.binding()))
        });
        loaded.push(Loaded {
            path,
            name,
            definition,
            fingerprint,
        });
    }
    Ok(loaded)
}
