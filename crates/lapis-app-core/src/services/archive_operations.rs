//! Read operations from confirmed official package bytes.
mod notebook;
use super::{Client, plugin_operations::*};
use crate::plugins::assets;
use lapis_app_protocol::{content::*, operations::*};
use lapis_plugin_jobs::{ExecutionLimits, JobHost, execute_value};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{io::Read, sync::Arc, time::Duration};

pub const SCOPE: &str = "plugins:read";
const SOURCE_LIMIT: usize = 1024 * 1024;

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Declaration {
    descriptor: OperationDescriptor,
    source: Source,
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Source {
    None,
    Text,
    Directory,
    MarkdownDirectory,
    NotebookOutput,
}

struct Provider {
    operations: Vec<Declaration>,
    module: String,
}

pub(super) fn snapshot_key(client: &Client, key: &str) -> String {
    format!("{}/{}", client.descriptor().vault_id, key)
}

pub(super) fn load(client: &Client) -> Result<OperationRegistry, ContentError> {
    let state = client.vault.lock().map_err(|_| unavailable())?;
    state.require_client(client.id).map_err(|_| unavailable())?;
    state
        .root
        .verify_physical_root()
        .map_err(|_| unavailable())?;
    let mut registry = OperationRegistry::default();
    let Ok(enabled) = assets::read_config(&state.root, ".lapis/community-plugins.json") else {
        return Ok(registry);
    };
    let Some(enabled) = enabled.as_array() else {
        return Ok(registry);
    };
    let mut plugins = std::collections::BTreeSet::new();
    for plugin in enabled.iter().filter_map(Value::as_str).take(128) {
        if !super::plugin_operations::identifier(plugin)
            || matches!(plugin, "context" | "cli" | "notes" | "skills" | "plugins")
            || !plugins.insert(plugin)
        {
            continue;
        }
        let Ok(Some((catalog, module))) = assets::read_operation_bundle(&state.root, plugin) else {
            continue;
        };
        let Ok(operations) = serde_json::from_slice::<Vec<Declaration>>(&catalog.bytes) else {
            continue;
        };
        if operations.len() > 32
            || !operations.iter().all(|op| {
                op.descriptor.plugin_id == plugin
                    && (!matches!(op.source, Source::NotebookOutput) || plugin == "lapis-notebook")
                    && op.descriptor.effect == ContentEffect::ReadOnly
                    && op.descriptor.permission == format!("{plugin}:read")
            })
        {
            continue;
        }
        let Ok(source) = String::from_utf8(module.bytes) else {
            continue;
        };
        let binding = format!("{}:{}", catalog.sha256, module.sha256);
        let _ = registry.register_archive(
            Arc::new(Provider {
                operations,
                module: source,
            }),
            &binding,
        );
    }
    Ok(registry)
}

fn unavailable() -> ContentError {
    failure(
        ContentErrorCode::Unavailable,
        "Packaged operation unavailable",
    )
}

fn validate_public(path: &str) -> Result<(), ContentError> {
    validate_content_path(path)?;
    if path.split('/').any(|part| part.starts_with('.')) {
        return Err(failure(
            ContentErrorCode::InvalidRequest,
            "Expected a public vault path",
        ));
    }
    Ok(())
}

impl Source {
    fn read(self, client: &Client, input: &Value) -> Result<Value, ContentError> {
        let state = client.vault.lock().map_err(|_| unavailable())?;
        state.require_client(client.id).map_err(|_| unavailable())?;
        match self {
            Self::NotebookOutput => {
                drop(state);
                notebook::source(client, input)
            }
            Self::None => Ok(Value::Null),
            Self::Text => {
                let path = input["path"].as_str().ok_or_else(|| {
                    failure(
                        ContentErrorCode::InvalidRequest,
                        "A vault-relative file is required",
                    )
                })?;
                validate_public(path)?;
                let mut bytes = Vec::new();
                state
                    .root
                    .open_file(path)
                    .map_err(|_| unavailable())?
                    .take(SOURCE_LIMIT as u64 + 1)
                    .read_to_end(&mut bytes)
                    .map_err(|_| unavailable())?;
                if bytes.len() > SOURCE_LIMIT {
                    return Err(failure(
                        ContentErrorCode::TooLarge,
                        "Saved file exceeds the operation limit",
                    ));
                }
                let version = format!("{:x}", Sha256::digest(&bytes));
                let text = String::from_utf8(bytes).map_err(|_| {
                    failure(
                        ContentErrorCode::InvalidRequest,
                        "Saved file must be UTF-8 text",
                    )
                })?;
                Ok(json!({ "path": path, "text": text, "version": version }))
            }
            Self::Directory | Self::MarkdownDirectory => {
                let directory = input["directory"].as_str().unwrap_or_default();
                if !directory.is_empty() {
                    validate_public(directory)?;
                }
                let mut paths = state
                    .root
                    .list(directory)
                    .map_err(|_| unavailable())?
                    .files
                    .into_iter()
                    .filter(|name| validate_public(name).is_ok())
                    .collect::<Vec<_>>();
                paths.sort();
                if paths.len() > 512 {
                    return Err(failure(
                        ContentErrorCode::TooLarge,
                        "Select a narrower directory",
                    ));
                }
                for path in &mut paths {
                    if !directory.is_empty() {
                        *path = format!("{directory}/{path}");
                    }
                }
                if matches!(self, Self::Directory) {
                    return Ok(json!({ "paths": paths }));
                }
                let mut files = Vec::new();
                let mut remaining = SOURCE_LIMIT;
                for path in paths.into_iter().filter(|path| {
                    path.rsplit_once('.').is_some_and(|(_, extension)| {
                        extension.eq_ignore_ascii_case("md")
                            || extension.eq_ignore_ascii_case("markdown")
                    })
                }) {
                    let mut bytes = Vec::new();
                    state
                        .root
                        .open_file(&path)
                        .map_err(|_| unavailable())?
                        .take(remaining as u64 + 1)
                        .read_to_end(&mut bytes)
                        .map_err(|_| unavailable())?;
                    remaining = remaining.checked_sub(bytes.len()).ok_or_else(|| {
                        failure(
                            ContentErrorCode::TooLarge,
                            "Select a smaller Markdown directory",
                        )
                    })?;
                    let text = String::from_utf8(bytes).map_err(|_| {
                        failure(
                            ContentErrorCode::InvalidRequest,
                            "Saved Markdown must be UTF-8 text",
                        )
                    })?;
                    files.push(json!({ "path": path, "text": text }));
                }
                Ok(json!({ "files": files }))
            }
        }
    }
}

struct NoHostIo;

impl JobHost for NoHostIo {
    fn invoke(&self, _: &str, _: Value) -> Result<Value, String> {
        Err("Archive operations have no ambient host access".into())
    }

    fn cancelled(&self) -> bool {
        false
    }
}

impl OperationProvider for Provider {
    fn descriptors(&self) -> Vec<OperationDescriptor> {
        self.operations
            .iter()
            .map(|op| op.descriptor.clone())
            .collect()
    }

    fn available(&self, _: &Client) -> Result<bool, ContentError> {
        Ok(true)
    }

    fn invoke(
        &self,
        client: &Client,
        id: &str,
        request: &OperationRequest,
    ) -> Result<Value, ContentError> {
        let operation = self
            .operations
            .iter()
            .find(|op| op.descriptor.id == id)
            .ok_or_else(unavailable)?;
        let source = operation.source.read(client, &request.input)?;
        execute_value(
            &self.module,
            &json!({ "operation": id, "input": request.input, "source": source }),
            Arc::new(NoHostIo),
            ExecutionLimits {
                duration: Duration::from_secs(3),
                ..ExecutionLimits::default()
            },
        )
        .map_err(|_| unavailable())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::{
        Runtime,
        content::{ContentGrants, ContentVault},
    };
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    use ring::signature::Ed25519KeyPair;
    use std::{fs, path::Path};
    use uuid::Uuid;

    fn install(root: &Path, module: &str) {
        let directory = root.join(".lapis/plugins/fixture");
        fs::create_dir_all(&directory).unwrap();
        let manifest = json!({
            "id":"fixture","version":"1.0.0",
            "lapis":{"contributes":{"readOperationBundle":{"version":1,"catalog":"catalog.json","module":"read.mjs"}}}
        });
        let catalog = json!([{"source":"text","descriptor":{
            "plugin_id":"fixture","id":"read","version":1,"description":"Read a saved file",
            "effect":"read_only","permission":"fixture:read",
            "input_schema":{"type":"object","required":["path"],"additionalProperties":false,"properties":{"path":{"type":"string"}}},
            "output_schema":{"type":"object"},
            "help":{"command":["fixture","read"],"summary":"Read a saved file","markdown":"Read a saved file",
                "examples":[],"keywords":[],"arguments":[{"flag":"path","field":"path","description":"Saved file","required":true,"json":false}]}
        }}]);
        let files: Vec<_> = [
            ("manifest.json", manifest.to_string()),
            ("catalog.json", catalog.to_string()),
            ("read.mjs", module.to_owned()),
        ]
        .into_iter()
        .map(|(path, body)| {
            fs::write(directory.join(path), &body).unwrap();
            json!({"path":path,"size":body.len(),"sha256":format!("{:x}",Sha256::digest(body))})
        })
        .collect();
        let signed = json!({
            "schemaVersion":1,"type":"lapis.plugin.release","channel":"official",
            "pluginId":"fixture","version":"1.0.0","files":files
        });
        let mut bytes = String::new();
        crate::plugins::release_proof::canonical_json(&signed, &mut bytes).unwrap();
        let pair = Ed25519KeyPair::from_seed_unchecked(&[3; 32]).unwrap();
        let proof = json!({
            "signed":signed,"signatures":[{"keyId":"operation-test","alg":"ed25519",
                "sig":STANDARD.encode(pair.sign(bytes.as_bytes()))}]
        })
        .to_string();
        fs::write(directory.join("release.signed.json"), &proof).unwrap();
        fs::write(root.join(".lapis/community-plugins.json"), r#"["fixture"]"#).unwrap();
        fs::write(root.join(".lapis/installed-plugins.json"), json!({
            "schemaVersion":1,"plugins":{"fixture":{"pluginId":"fixture","installedVersion":"1.0.0",
                "provenance":"official","releaseManifestSha256":format!("{:x}",Sha256::digest(proof)),
                "files":files}}
        }).to_string()).unwrap();
    }

    #[test]
    fn markdown_directory_excludes_hidden_and_non_markdown_files() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir(root.path().join("meetings")).unwrap();
        fs::write(root.path().join("meetings/visible.MD"), "visible").unwrap();
        fs::write(root.path().join("meetings/.private.md"), "private").unwrap();
        fs::write(root.path().join("meetings/recording.mp3"), "binary").unwrap();
        let runtime = Runtime::default();
        let owner = runtime.admit(Uuid::new_v4(), root.path()).unwrap();
        let client = owner.attach().unwrap();
        assert_eq!(
            Source::MarkdownDirectory
                .read(&client, &json!({"directory":"meetings"}))
                .unwrap(),
            json!({"files":[{"path":"meetings/visible.MD","text":"visible"}]})
        );
    }

    #[test]
    fn archive_commands_require_a_fresh_grant_for_the_installed_vault() {
        let selected = tempfile::tempdir().unwrap();
        let sibling = tempfile::tempdir().unwrap();
        let selected_id = Uuid::new_v4();
        let sibling_id = Uuid::new_v4();
        let runtime = Runtime::default();
        let first = runtime.admit(selected_id, selected.path()).unwrap();
        let second = runtime.admit(sibling_id, sibling.path()).unwrap();
        let grants = ContentGrants::with_operations(Arc::new(OperationRegistry::default()));
        grants.set_enabled(true).unwrap();
        let issue = || {
            grants
                .issue_named_operations(
                    "Fixture",
                    vec![
                        ContentVault {
                            name: "Selected".into(),
                            client: first.attach().unwrap(),
                        },
                        ContentVault {
                            name: "Sibling".into(),
                            client: second.attach().unwrap(),
                        },
                    ],
                    Duration::from_secs(60),
                    &[SCOPE.into()],
                )
                .unwrap()
        };
        let previous = issue();
        let source = "export function run(ctx) { return { copied:ctx.source.text }; }";
        install(selected.path(), source);
        let root = crate::vault::VaultRoot::open(selected.path()).unwrap();
        assert!(
            assets::read_operation_bundle(&root, "fixture")
                .unwrap()
                .is_some()
        );
        fs::write(selected.path().join("visible.md"), "vault text").unwrap();
        let current = issue();
        let token = current.token.expose_secret();
        let catalog = |credential, vault| {
            grants
                .operation_catalog(credential, vault)
                .unwrap()
                .operations
        };
        assert!(catalog(previous.token.expose_secret(), selected_id).is_empty());
        assert!(catalog(token, sibling_id).is_empty());
        assert_eq!(catalog(token, selected_id).len(), 1);
        let invoke = |credential, vault, path| {
            grants
                .invoke_operation(
                    credential,
                    vault,
                    "fixture",
                    "read",
                    OperationRequest {
                        protocol_version: 1,
                        request_id: Uuid::new_v4(),
                        version: 1,
                        input: json!({"path":path}),
                    },
                )
                .outcome
        };
        assert!(
            matches!(invoke(token,selected_id,"visible.md"),OperationOutcome::Ok{value} if value["copied"]=="vault text")
        );
        assert!(matches!(
            invoke(token, selected_id, ".lapis/installed-plugins.json"),
            OperationOutcome::Error { .. }
        ));
        assert!(matches!(
            invoke(token, sibling_id, "visible.md"),
            OperationOutcome::Error { .. }
        ));
        install(
            selected.path(),
            "export function run(ctx) { return ctx.network.request({}); }",
        );
        assert!(catalog(token, selected_id).is_empty());
        let updated = issue();
        assert_eq!(catalog(updated.token.expose_secret(), selected_id).len(), 1);
        assert!(matches!(
            invoke(updated.token.expose_secret(), selected_id, "visible.md"),
            OperationOutcome::Error { .. }
        ));
        fs::write(selected.path().join(".lapis/community-plugins.json"), "[]").unwrap();
        assert!(catalog(updated.token.expose_secret(), selected_id).is_empty());
    }
}
