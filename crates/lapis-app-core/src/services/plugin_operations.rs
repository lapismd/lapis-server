//! Trusted compiled providers. Transports never receive native clients.
use super::{Client, archive_operations, content::ContentVault};
use crate::plugins::assets;
use lapis_app_protocol::{content::*, operations::*};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, sync::Arc};

type Result<T> = std::result::Result<T, ContentError>;
pub fn failure(code: ContentErrorCode, message: &str) -> ContentError {
    ContentError {
        code,
        message: message.into(),
        effect: ContentEffectStatus::NotStarted,
    }
}

pub trait OperationProvider: Send + Sync {
    fn descriptors(&self) -> Vec<OperationDescriptor>;
    fn available(&self, client: &Client) -> Result<bool>;
    /// Runs on the content boundary's retained blocking worker.
    fn invoke(&self, client: &Client, id: &str, request: &OperationRequest) -> Result<Value>;
}

struct Entry {
    descriptor: OperationDescriptor,
    digest: String,
    input: jsonschema::Validator,
    output: jsonschema::Validator,
    provider: Arc<dyn OperationProvider>,
    require_installation: bool,
}

impl Entry {
    fn available(&self, client: &Client) -> Result<bool> {
        if self.require_installation {
            let state = client.vault.lock().map_err(|_| {
                failure(
                    ContentErrorCode::Unavailable,
                    "Operation vault is unavailable",
                )
            })?;
            state.require_client(client.id).map_err(|_| {
                failure(
                    ContentErrorCode::Unavailable,
                    "Operation vault is unavailable",
                )
            })?;
            let declared = assets::enabled_manifest(&state.root, &self.descriptor.plugin_id)
                .ok()
                .flatten()
                .and_then(|manifest| {
                    manifest["lapis"]["contributes"]["operations"]
                        .as_array()
                        .map(|operations| {
                            operations.iter().any(|operation| {
                                operation["id"] == self.descriptor.id
                                    && operation["version"] == self.descriptor.version
                            })
                        })
                })
                .unwrap_or(false);
            if !declared {
                return Ok(false);
            }
        }
        self.provider.available(client)
    }
}

#[derive(Default)]
pub struct OperationRegistry {
    entries: BTreeMap<String, Entry>,
}

pub fn operation_key(plugin: &str, id: &str) -> String {
    format!("{plugin}.{id}")
}
pub(super) fn identifier(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && value
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}
const RESERVED: &[&str] = &["help", "version", "capabilities", "vault", "note", "mcp"];

impl OperationRegistry {
    pub fn installed_descriptors(&self) -> impl Iterator<Item = &OperationDescriptor> {
        self.entries.values().map(|entry| &entry.descriptor)
    }

    pub fn permissions(&self) -> Vec<String> {
        self.entries
            .values()
            .map(|entry| entry.descriptor.permission.clone())
            .chain([archive_operations::SCOPE.to_owned()])
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect()
    }
    /// Registration is transactional: a bad provider publishes no partial catalog.
    pub fn register(&mut self, provider: Arc<dyn OperationProvider>) -> Result<()> {
        self.register_provider(provider, false, None)
    }

    /// Compiled plugin providers still need an enabled installation in each vault.
    pub fn register_installed(&mut self, provider: Arc<dyn OperationProvider>) -> Result<()> {
        self.register_provider(provider, true, None)
    }

    pub(super) fn register_archive(
        &mut self,
        provider: Arc<dyn OperationProvider>,
        binding: &str,
    ) -> Result<()> {
        self.register_provider(provider, false, Some(binding))
    }

    fn register_provider(
        &mut self,
        provider: Arc<dyn OperationProvider>,
        require_installation: bool,
        binding: Option<&str>,
    ) -> Result<()> {
        let descriptors = provider.descriptors();
        if descriptors.is_empty()
            || descriptors.len() > 128
            || self.entries.len() + descriptors.len() > 256
        {
            return Err(failure(
                ContentErrorCode::TooLarge,
                "Operation catalog exceeds bounds",
            ));
        }
        let mut pending = BTreeMap::new();
        for descriptor in descriptors {
            let key = operation_key(&descriptor.plugin_id, &descriptor.id);
            let command = &descriptor.help.command;
            let invalid = !identifier(&descriptor.plugin_id)
                || !identifier(&descriptor.id)
                || descriptor.version == 0
                || descriptor.description.trim().is_empty()
                || descriptor.description.len() > 4096
                || descriptor.help.markdown.len() > 32768
                || descriptor.help.summary.trim().is_empty()
                || !matches!(command.as_slice(), [root, action] if root == &descriptor.plugin_id && action == &descriptor.id)
                || RESERVED.contains(&descriptor.plugin_id.as_str())
                || !descriptor
                    .permission
                    .starts_with(&format!("{}:", descriptor.plugin_id))
                || !matches!(
                    descriptor.input_schema.get("type").and_then(Value::as_str),
                    Some("object")
                )
                || descriptor.input_schema.get("additionalProperties") != Some(&Value::Bool(false))
                || descriptor.input_schema["properties"]
                    .get("vault_id")
                    .is_some()
                || descriptor.input_schema["properties"]
                    .get("invocation_id")
                    .is_some()
                || ["capabilities", "list_vaults", "list_notes", "read_note"]
                    .contains(&format!("{}_{}", descriptor.plugin_id, descriptor.id).as_str());
            if invalid || self.entries.contains_key(&key) || pending.contains_key(&key) {
                return Err(failure(
                    ContentErrorCode::InvalidRequest,
                    "Invalid or duplicate operation descriptor",
                ));
            }
            let mut flags = std::collections::BTreeSet::new();
            let mut fields = std::collections::BTreeSet::new();
            for arg in &descriptor.help.arguments {
                if !identifier(&arg.flag)
                    || [
                        "help",
                        "target",
                        "vault",
                        "token-file",
                        "token-stdin",
                        "json",
                        "timeout-ms",
                        "input-file",
                        "invocation-id",
                    ]
                    .contains(&arg.flag.as_str())
                    || ["help", "vault", "input-file", "invocation-id"]
                        .contains(&arg.field.as_str())
                    || !flags.insert(&arg.flag)
                    || !fields.insert(&arg.field)
                    || descriptor.input_schema["properties"]
                        .get(&arg.field)
                        .is_none()
                {
                    return Err(failure(
                        ContentErrorCode::InvalidRequest,
                        "Invalid operation CLI argument",
                    ));
                }
            }
            if descriptor.input_schema["required"]
                .as_array()
                .is_some_and(|required| {
                    required.iter().any(|name| {
                        !fields
                            .iter()
                            .any(|field| Some(field.as_str()) == name.as_str())
                    })
                })
            {
                return Err(failure(
                    ContentErrorCode::InvalidRequest,
                    "Required input has no CLI mapping",
                ));
            }
            let input = jsonschema::validator_for(&descriptor.input_schema).map_err(|_| {
                failure(
                    ContentErrorCode::InvalidRequest,
                    "Invalid operation input schema",
                )
            })?;
            let output = jsonschema::validator_for(&descriptor.output_schema).map_err(|_| {
                failure(
                    ContentErrorCode::InvalidRequest,
                    "Invalid operation output schema",
                )
            })?;
            let digest = format!(
                "{:x}",
                Sha256::digest(serde_json::to_vec(&descriptor).map_err(|_| failure(
                    ContentErrorCode::InvalidRequest,
                    "Invalid descriptor"
                ))?)
            );
            pending.insert(
                key,
                Entry {
                    descriptor,
                    digest: if let Some(binding) = binding {
                        format!("{:x}", Sha256::digest(format!("{digest}:{binding}")))
                    } else {
                        digest
                    },
                    input,
                    output,
                    provider: provider.clone(),
                    require_installation,
                },
            );
        }
        self.entries.extend(pending);
        Ok(())
    }

    pub fn snapshot(&self, permissions: &[String]) -> Result<BTreeMap<String, String>> {
        if permissions.len() > 128
            || permissions.iter().any(|permission| {
                permission != archive_operations::SCOPE
                    && !self
                        .entries
                        .values()
                        .any(|e| &e.descriptor.permission == permission)
            })
        {
            return Err(failure(
                ContentErrorCode::InvalidRequest,
                "Unknown operation permission",
            ));
        }
        Ok(self
            .entries
            .iter()
            .filter(|(_, entry)| permissions.contains(&entry.descriptor.permission))
            .map(|(key, entry)| (key.clone(), entry.digest.clone()))
            .collect())
    }

    /// Archive commands are granted by exact package content and vault identity.
    pub fn snapshot_for_vaults(
        &self,
        permissions: &[String],
        vaults: &[ContentVault],
    ) -> Result<BTreeMap<String, String>> {
        self.snapshot_for_clients(permissions, vaults.iter().map(|vault| &vault.client))
    }

    pub fn snapshot_for_clients<'a>(
        &self,
        permissions: &[String],
        clients: impl Iterator<Item = &'a Client>,
    ) -> Result<BTreeMap<String, String>> {
        let mut snapshot = self.snapshot(permissions)?;
        if permissions
            .iter()
            .any(|permission| permission == archive_operations::SCOPE)
        {
            for client in clients {
                let archive = archive_operations::load(client)?;
                for (key, entry) in archive.entries {
                    if !self.entries.contains_key(&key) {
                        if snapshot.len() >= 1024 {
                            return Err(failure(
                                ContentErrorCode::TooLarge,
                                "Operation grant exceeds bounds",
                            ));
                        }
                        snapshot
                            .insert(archive_operations::snapshot_key(client, &key), entry.digest);
                    }
                }
            }
        }
        Ok(snapshot)
    }

    pub fn catalog(
        &self,
        client: &Client,
        snapshot: &BTreeMap<String, String>,
    ) -> Result<Vec<OperationDescriptor>> {
        let mut descriptors: Vec<_> = self
            .entries
            .iter()
            .filter(|(key, entry)| snapshot.get(*key) == Some(&entry.digest))
            .filter_map(|(_, entry)| match entry.available(client) {
                Ok(true) => Some(Ok(entry.descriptor.clone())),
                Ok(false) => None,
                Err(error) => Some(Err(error)),
            })
            .collect::<Result<_>>()?;
        let prefix = archive_operations::snapshot_key(client, "");
        if snapshot
            .range(prefix.clone()..)
            .next()
            .is_some_and(|(key, _)| key.starts_with(&prefix))
        {
            let archive = archive_operations::load(client)?;
            descriptors.extend(archive.entries.into_iter().filter_map(|(key, entry)| {
                (!self.entries.contains_key(&key)
                    && snapshot.get(&archive_operations::snapshot_key(client, &key))
                        == Some(&entry.digest))
                .then_some(entry.descriptor)
            }));
        }
        Ok(descriptors)
    }

    pub fn invoke(
        &self,
        client: &Client,
        snapshot: &BTreeMap<String, String>,
        key: &str,
        request: &OperationRequest,
        authorize: &dyn Fn() -> Result<()>,
    ) -> Result<Value> {
        let denied = || {
            failure(
                ContentErrorCode::PermissionDenied,
                "Operation is not admitted",
            )
        };
        let archive;
        let entry = if let Some(entry) = self.entries.get(key) {
            (snapshot.get(key) == Some(&entry.digest))
                .then_some(entry)
                .ok_or_else(denied)?
        } else {
            let binding = archive_operations::snapshot_key(client, key);
            let expected = snapshot.get(&binding).ok_or_else(denied)?;
            archive = archive_operations::load(client)?;
            archive
                .entries
                .get(key)
                .filter(|entry| &entry.digest == expected)
                .ok_or_else(denied)?
        };
        if request.protocol_version != OPERATION_PROTOCOL_MAJOR
            || request.version != entry.descriptor.version
        {
            return Err(failure(
                ContentErrorCode::ProtocolMismatch,
                "Operation version mismatch",
            ));
        }
        if request.request_id.is_nil() || !entry.input.is_valid(&request.input) {
            return Err(failure(
                ContentErrorCode::InvalidRequest,
                "Invalid operation input",
            ));
        }
        if !entry.available(client)? {
            return Err(failure(
                ContentErrorCode::Unavailable,
                "Plugin provider is disabled; the plugin must be installed and enabled in the vault",
            ));
        }
        authorize()?;
        let value = entry
            .provider
            .invoke(client, &entry.descriptor.id, request)?;
        if !entry.output.is_valid(&value) {
            return Err(ContentError {
                effect: if entry.descriptor.effect == ContentEffect::Write {
                    ContentEffectStatus::Unknown
                } else {
                    ContentEffectStatus::NotStarted
                },
                ..failure(
                    ContentErrorCode::OutcomeUnknown,
                    "Invalid provider result; inspect before retrying",
                )
            });
        }
        Ok(value)
    }
}
