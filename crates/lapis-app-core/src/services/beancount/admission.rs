use super::{Project, invalid};
use crate::{
    plugins::assets,
    services::{Error, Result, Work},
    vault::VaultRoot,
};
use serde_json::{Value, json};

pub(super) struct Installed {
    pub root: VaultRoot,
    pub fingerprint: String,
    pub module: String,
}

pub(super) fn admit(work: &Work, project: &Project, expected: Option<&str>) -> Result<Installed> {
    work.require_native_service_trust()?;
    let root = {
        let state = work.vault.lock()?;
        state.require_open()?;
        state.root.try_clone()?
    };
    let installed = assets::read_config(&root, ".lapis/installed-plugins.json")?;
    let record = &installed["plugins"]["beancount"];
    if installed["schemaVersion"] != 1
        || record["pluginId"] != "beancount"
        || record.get("revoked").is_some_and(|v| !v.is_null())
    {
        return Err(Error::denied());
    }
    let enabled = optional(&root, ".lapis/community-plugins.json")?;
    let disabled = optional(&root, ".lapis/core-plugins.json")?;
    let enabled = enabled
        .as_array()
        .ok_or_else(|| invalid("Invalid plugin enablement"))?;
    let disabled = disabled
        .as_array()
        .or_else(|| disabled["disabled"].as_array())
        .ok_or_else(|| invalid("Invalid plugin enablement"))?;
    if !enabled.iter().any(|v| v == "beancount") || disabled.iter().any(|v| v == "beancount") {
        return Err(Error::denied());
    }
    let version = record["installedVersion"]
        .as_str()
        .ok_or_else(|| invalid("Invalid installed bank version"))?;
    let fingerprint = assets::installation_fingerprint(&root, "beancount")?;
    if expected.is_some_and(|expected| expected != fingerprint) {
        return Err(Error::denied());
    }
    let manifest = assets::read(&root, "beancount", version, &fingerprint, "manifest.json")?;
    if manifest.bytes.len() > 65536 {
        return Err(invalid("Bank manifest exceeds bounds"));
    }
    let manifest: Value =
        serde_json::from_slice(&manifest.bytes).map_err(|_| invalid("Invalid bank manifest"))?;
    if manifest["id"] != "beancount"
        || manifest["version"] != version
        || !["requiredCapabilities", "optionalCapabilities"]
            .iter()
            .any(|field| {
                manifest[*field]
                    .as_array()
                    .is_some_and(|caps| caps.iter().any(|c| c == "plugin:services"))
            })
    {
        return Err(Error::denied());
    }
    if !root
        .stat(&project.entry)?
        .is_some_and(|file| file.r#type == "file")
    {
        return Err(Error::denied());
    }
    // Opening the record store also validates this project and ledger capability.
    let module = assets::read(
        &root,
        "beancount",
        version,
        &fingerprint,
        "native/lunchflow.mjs",
    )?;
    if module.bytes.len() > 1024 * 1024 {
        return Err(invalid("Bank module exceeds bounds"));
    }
    let module = String::from_utf8(module.bytes).map_err(|_| invalid("Invalid bank module"))?;
    if project.id.is_empty() || project.entry.is_empty() {
        return Err(invalid("Invalid bank project"));
    }
    Ok(Installed {
        root,
        fingerprint,
        module,
    })
}

fn optional(root: &VaultRoot, path: &str) -> Result<Value> {
    if root.stat(path)?.is_some() {
        Ok(assets::read_config(root, path)?)
    } else {
        Ok(json!([]))
    }
}
