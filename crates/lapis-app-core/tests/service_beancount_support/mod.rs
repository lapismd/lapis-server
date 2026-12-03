mod history;
mod configuration;
use lapis_app_core::{
    credentials::{CredentialError, PluginGrants, ScopedCredentialStore, SecretBytes, SecretName},
    network::NetworkAuthority,
    services::{
        Client, JobStorage, Runtime, beancount::register_bank_service_with_network,
        plugin_services::PluginServiceRegistry,
    },
};
use lapis_app_protocol::plugin_services::*;
use lapis_plugin_jobs::{JobCommand, JobHost};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs,
    sync::{Arc, Mutex},
};
use uuid::Uuid;

#[derive(Default)]
pub struct Secrets(Mutex<HashMap<String, Vec<u8>>>);
impl ScopedCredentialStore for Secrets {
    fn get(&self, name: &SecretName) -> Result<Option<SecretBytes>, CredentialError> {
        self.0
            .lock()
            .unwrap()
            .get(name.as_str())
            .cloned()
            .map(SecretBytes::new)
            .transpose()
    }
    fn set(&self, name: &SecretName, value: &SecretBytes) -> Result<(), CredentialError> {
        self.0
            .lock()
            .unwrap()
            .insert(name.as_str().into(), value.expose_secret().to_vec());
        Ok(())
    }
    fn delete(&self, name: &SecretName) -> Result<(), CredentialError> {
        self.0.lock().unwrap().remove(name.as_str());
        Ok(())
    }
}

type Hook = Arc<dyn Fn() + Send + Sync>;
struct Network(Arc<dyn NetworkAuthority>, Hook);
impl JobHost for Network {
    fn cancelled(&self) -> bool {
        self.0.check_admission().is_err()
    }
    fn invoke(&self, action: &str, input: Value) -> Result<Value, String> {
        assert_eq!(action, "network.request");
        self.0.check_admission().map_err(|e| e.to_string())?;
        let key = self
            .0
            .credentials()
            .map_err(|e| e.to_string())?
            .get(&SecretName::new("api-key").unwrap())
            .map_err(|_| "Credential unavailable")?
            .ok_or("Missing credential")?;
        assert_eq!(key.expose_secret(), b"synthetic-secret");
        let body = if input["url"].as_str().unwrap().ends_with("/accounts") {
            json!([{"id":"one","name":"Checking"}])
        } else {
            json!([{"id":"tx-one","amount":"12.34"}])
        };
        (self.1)();
        Ok(json!({"status":200,"headers":{},"body":body.to_string()}))
    }
}

const MODULE: &str = r#"export function run(ctx) {
 const url = 'https://www.lunchflow.app/api/v1/accounts' + (ctx.action === 'sync' ? '/' + ctx.accountId + '/transactions' : '');
 const records = JSON.parse(ctx.network.request({url,method:'GET',credential:'api-key',headers:{accept:'application/json'}}).body);
 if (ctx.action === 'discover') return records;
 return {records,transactions:records.map(r=>({ok:true,transaction:{id:r.id}})),
 importIds:records.map(r=>ctx.sourceId+':'+ctx.accountId+':'+r.id),checkpoint:{lastSyncedAt:ctx.now}};
}"#;

type Scopes = Arc<Mutex<HashMap<(Uuid, String, String), Arc<Secrets>>>>;
pub struct Fixture {
    pub scopes: Scopes,
    pub vault: tempfile::TempDir,
    _profile: tempfile::TempDir,
    pub runtime: Runtime,
    pub client: Client,
    pub registry: PluginServiceRegistry,
    pub lease: Uuid,
}
impl Fixture {
    pub fn new(trusted: bool) -> Self {
        Self::with_hook(trusted, Arc::new(|| {}))
    }
    pub fn with_hook(trusted: bool, hook: Hook) -> Self {
        Self::with_custody(trusted, hook, Arc::default())
    }
    pub fn with_custody(trusted: bool, hook: Hook, scopes: Scopes) -> Self {
        let vault = tempfile::tempdir().unwrap();
        let profile = tempfile::tempdir().unwrap();
        fs::create_dir_all(vault.path().join(".lapis/plugins/beancount/native")).unwrap();
        fs::write(
            vault.path().join("main.beancount"),
            "2026-01-01 open Assets:Bank\n",
        )
        .unwrap();
        let manifest =
            json!({"id":"beancount","version":"1.0.0","requiredCapabilities":["plugin:services"]})
                .to_string();
        let files: Vec<_> = [("manifest.json",manifest.as_str()),("native/lunchflow.mjs",MODULE)].into_iter().map(|(path, text)| {
            fs::write(vault.path().join(".lapis/plugins/beancount").join(path),text).unwrap();
            json!({"path":path,"size":text.len(),"sha256":format!("{:x}",Sha256::digest(text.as_bytes()))})
        }).collect();
        fs::write(vault.path().join(".lapis/installed-plugins.json"),json!({"schemaVersion":1,"plugins":{"beancount":{"pluginId":"beancount","installedVersion":"1.0.0","files":files}}}).to_string()).unwrap();
        fs::write(
            vault.path().join(".lapis/community-plugins.json"),
            "[\"beancount\"]",
        )
        .unwrap();
        let retained_scopes = scopes.clone();
        let storage = JobStorage::new(profile.path())
            .unwrap()
            .with_credentials(Arc::new(move |vault, plugin, scope| {
                assert_eq!(plugin, "beancount");
                assert!(scope.starts_with("bank-service:"));
                Ok(scopes
                    .lock()
                    .unwrap()
                    .entry((vault, plugin.into(), scope.into()))
                    .or_default()
                    .clone() as Arc<dyn ScopedCredentialStore>)
            }));
        let runtime = Runtime::default().with_jobs(storage);
        let client = runtime
            .admit(Uuid::new_v4(), vault.path())
            .unwrap()
            .attach()
            .unwrap();
        client
            .plugin_jobs(JobCommand::Fence {
                trusted,
                safe_mode: false,
            })
            .unwrap();
        let mut registry = PluginServiceRegistry::default();
        register_bank_service_with_network(
            &mut registry,
            PluginGrants::parse("beancount").unwrap(),
            Arc::new(move |authority, _| {
                Ok(Arc::new(Network(authority, hook.clone())) as Arc<dyn JobHost>)
            }),
        )
        .unwrap();
        let lease = match client
            .plugin_services(
                PluginServiceCommand::Open {
                    plugin: "beancount".into(),
                },
                &registry,
            )
            .unwrap()
        {
            PluginServiceReply::Opened { lease } => lease,
            _ => panic!("Expected native lease"),
        };
        Self {
            scopes: retained_scopes,
            vault,
            _profile: profile,
            runtime,
            client,
            registry,
            lease,
        }
    }
    pub fn call(&self, operation: &str, input: Value) -> lapis_app_core::services::Result<Value> {
        match self.client.plugin_services(
            PluginServiceCommand::Call {
                lease: self.lease,
                request: PluginServiceCall {
                    service: "beancount".into(),
                    version: 1,
                    operation: operation.into(),
                    input,
                },
            },
            &self.registry,
        )? {
            PluginServiceReply::Value { value } => Ok(value),
            _ => panic!("Expected native value"),
        }
    }
    pub fn project(&self) -> Value {
        json!({"id":"project-one","entry":"main.beancount"})
    }
}

impl Fixture {
    pub fn configure(&self, id: &str) {
        self.call("connection.configure", json!({"project":self.project(),"connection":{
            "id":id,"accounts":[{"id":"one","sourceAccount":"Assets:Bank","defaultCurrency":"GBP"}],"config":{}}})).unwrap();
    }
    pub fn credential(&self) {
        self.call(
            "credential.set",
            json!({"project":self.project(),"source":"bank-one","value":"synthetic-secret"}),
        )
        .unwrap();
    }
    pub fn records(&self) -> Value {
        serde_json::from_slice(
            &fs::read(
                self.vault
                    .path()
                    .join(".lapis/beancount/project-one/state.json"),
            )
            .unwrap(),
        )
        .unwrap()
    }
}

impl Fixture {
    pub fn reopen(&mut self) {
        let id = self.client.descriptor().vault_id;
        self.client.detach().unwrap();
        self.runtime.close_vault(id).unwrap();
        self.client = self
            .runtime
            .admit(id, self.vault.path())
            .unwrap()
            .attach()
            .unwrap();
        self.lease = match self
            .client
            .plugin_services(
                PluginServiceCommand::Open {
                    plugin: "beancount".into(),
                },
                &self.registry,
            )
            .unwrap()
        {
            PluginServiceReply::Opened { lease } => lease,
            _ => panic!("Expected lease"),
        };
    }
}
