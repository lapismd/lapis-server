use lapis_app_core::{
    credentials::PluginGrants,
    services::{beancount::register_bank_service, plugin_services::PluginServiceRegistry},
};
use lapis_app_protocol::{ClientDescriptor, PROTOCOL_MAJOR};
use lapis_server::{
    config::{Config, VaultConfig},
    host::{Host, RemoteInstallation},
    http::{Authentication, VERSION_HEADER, router},
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{fs, path::Path, sync::Arc};
use uuid::Uuid;

const TOKEN: &str = "disposable-native-service-owner-token-0123456789";
const MODULE: &str = r#"export function run(ctx) {
 if(ctx.action==='discover') return [{id:'one',name:'Checking'}];
 return {records:[{id:'tx-one',amount:'12.34'}],transactions:[{ok:true,transaction:{id:'tx-one'}}],
 importIds:[ctx.sourceId+':'+ctx.accountId+':tx-one'],checkpoint:{lastSyncedAt:ctx.now}};
}"#;
fn install(root: &Path) {
    let plugin = root.join(".lapis/plugins/beancount");
    fs::create_dir_all(plugin.join("native")).unwrap();
    fs::write(root.join("main.beancount"), "2026-01-01 open Assets:Bank\n").unwrap();
    let manifest =
        json!({"id":"beancount","version":"1.0.0","requiredCapabilities":["plugin:services"]})
            .to_string();
    let files: Vec<_> = [("manifest.json",manifest.as_str()),("native/lunchflow.mjs",MODULE)].into_iter().map(|(path,text)| {
        fs::write(plugin.join(path),text).unwrap();
        json!({"path":path,"size":text.len(),"sha256":format!("{:x}",Sha256::digest(text.as_bytes()))})
    }).collect();
    fs::write(root.join(".lapis/installed-plugins.json"),json!({"schemaVersion":1,"plugins":{"beancount":{"pluginId":"beancount","installedVersion":"1.0.0","files":files}}}).to_string()).unwrap();
    fs::write(
        root.join(".lapis/community-plugins.json"),
        "[\"beancount\"]",
    )
    .unwrap();
}
struct Running {
    host: Arc<Host>,
    task: tokio::task::JoinHandle<()>,
    http: reqwest::Client,
    base: String,
}
impl Running {
    async fn start(root: &Path, id: Uuid, enabled: bool, unlocked: bool) -> Self {
        let profile = root.join("profile");
        fs::create_dir_all(&profile).unwrap();
        let key = root.join("key");
        fs::write(&key, [67; 32]).unwrap();
        let mut registry = PluginServiceRegistry::default();
        if enabled {
            register_bank_service(&mut registry, PluginGrants::parse("beancount").unwrap())
                .unwrap();
        }
        let host = Arc::new(
            Host::with_remote_profile(
                Config {
                    vaults: vec![VaultConfig {
                        id,
                        name: "Bank".into(),
                        root: root.join("vault"),
                    }],
                },
                &profile,
                vec![],
                false,
                RemoteInstallation {
                    key_file: unlocked.then_some(key),
                    credential_plugins: PluginGrants::parse("beancount").unwrap(),
                    ..Default::default()
                },
            )
            .unwrap()
            .with_plugin_services(registry),
        );
        let app = router(
            host.clone(),
            Authentication::token(TOKEN).unwrap(),
            "https://notes.example",
        )
        .unwrap();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let task = tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });
        Self {
            host,
            task,
            http: reqwest::Client::new(),
            base,
        }
    }
    fn auth(&self, request: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        request
            .bearer_auth(TOKEN)
            .header(VERSION_HEADER, PROTOCOL_MAJOR)
    }
    async fn attach(&self, id: Uuid, enabled: bool) -> ClientDescriptor {
        let reply = self
            .auth(
                self.http
                    .post(format!("{}/api/v3/vaults/{id}/clients", self.base)),
            )
            .json(&json!({"protocol_version":PROTOCOL_MAJOR}))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap();
        assert_eq!(
            reply.headers().get("x-lapis-plugin-services").is_some(),
            enabled
        );
        reply.json().await.unwrap()
    }
    fn url(&self, c: &ClientDescriptor) -> String {
        format!(
            "{}/api/v3/clients/{}/plugin-services",
            self.base, c.client_id
        )
    }
    async fn command(&self, c: &ClientDescriptor, command: Value) -> reqwest::Response {
        self.auth(self.http.post(self.url(c)))
            .json(&command)
            .send()
            .await
            .unwrap()
    }
    async fn open(&self, c: &ClientDescriptor) -> Value {
        self.command(c, json!({"kind":"open","plugin":"beancount"}))
            .await
            .error_for_status()
            .unwrap()
            .json::<Value>()
            .await
            .unwrap()["lease"]
            .clone()
    }
    async fn trust(&self, c: &ClientDescriptor) {
        self.fence(c, true).await;
    }
    async fn fence(&self, c: &ClientDescriptor, trusted: bool) {
        let r: Value = self.auth(self.http.post(format!("{}/api/v3/clients/{}/commands",self.base,c.client_id))).json(&json!({"protocol_version":PROTOCOL_MAJOR,"request_id":Uuid::new_v4(),"vault_id":c.vault_id,"generation":c.generation,"command":{"kind":"plugin_jobs","command":{"kind":"fence","trusted":trusted,"safeMode":false}}})).send().await.unwrap().error_for_status().unwrap().json().await.unwrap();
        assert_eq!(r["outcome"]["status"], "ok");
    }
    async fn call(
        &self,
        c: &ClientDescriptor,
        lease: &Value,
        op: &str,
        extra: Value,
    ) -> reqwest::Response {
        let mut input = json!({"project":{"id":"project-one","entry":"main.beancount"}});
        input
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        self.command(c,json!({"kind":"call","lease":lease,"request":{"service":"beancount","version":1,"operation":op,"input":input}})).await
    }
    async fn stop(self) {
        self.task.abort();
        let _ = self.task.await;
        let host = self.host;
        tokio::task::spawn_blocking(move || host.shutdown().unwrap())
            .await
            .unwrap();
    }
}
#[tokio::test]
async fn http_service_is_opt_in_authenticated_bounded_and_attachment_scoped() {
    let root = tempfile::tempdir().unwrap();
    fs::create_dir(root.path().join("vault")).unwrap();
    install(&root.path().join("vault"));
    let id = Uuid::new_v4();
    let server = Running::start(root.path(), id, false, true).await;
    let c = server.attach(id, false).await;
    assert_eq!(
        server
            .command(&c, json!({"kind":"open","plugin":"beancount"}))
            .await
            .status(),
        403
    );
    server.stop().await;
    let server = Running::start(root.path(), id, true, true).await;
    let c = server.attach(id, true).await;
    assert_eq!(
        server
            .http
            .get(server.url(&c))
            .send()
            .await
            .unwrap()
            .status(),
        401
    );
    let grants = server
        .auth(server.http.get(server.url(&c)))
        .send()
        .await
        .unwrap();
    assert_eq!(grants.headers()["cache-control"], "no-store");
    assert_eq!(grants.json::<Value>().await.unwrap(), json!(["beancount"]));
    assert_eq!(
        server
            .command(&c, json!({"kind":"open","plugin":"other"}))
            .await
            .status(),
        403
    );
    let lease = server.open(&c).await;
    let other = server.attach(id, true).await;
    assert_eq!(
        server
            .call(
                &other,
                &lease,
                "credential.status",
                json!({"source":"bank-one"})
            )
            .await
            .status(),
        403
    );
    server.fence(&c, false).await;
    assert_eq!(
        server
            .call(
                &c,
                &lease,
                "credential.status",
                json!({"source":"bank-one"})
            )
            .await
            .status(),
        403
    );
    server.trust(&c).await;
    assert_eq!(server.command(&c,json!({"kind":"call","lease":lease,"request":{"service":"beancount","version":1,"operation":"credential.status","input":{"large":"x".repeat(1024*1024)}}})).await.status(),400);
    assert_eq!(
        server
            .command(&c, json!({"kind":"close","lease":lease,"unknown":true}))
            .await
            .status(),
        422
    );
    server
        .command(&c, json!({"kind":"close","lease":lease}))
        .await
        .error_for_status()
        .unwrap();
    assert_eq!(
        server
            .call(
                &c,
                &lease,
                "credential.status",
                json!({"source":"bank-one"})
            )
            .await
            .status(),
        403
    );
    server.stop().await;
}
#[tokio::test]
async fn http_bank_workflow_uses_encrypted_custody_and_survives_cold_restart() {
    let root = tempfile::tempdir().unwrap();
    fs::create_dir(root.path().join("vault")).unwrap();
    install(&root.path().join("vault"));
    let id = Uuid::new_v4();
    let server = Running::start(root.path(), id, true, true).await;
    let c = server.attach(id, true).await;
    server.trust(&c).await;
    let lease = server.open(&c).await;
    let reply = server
        .call(
            &c,
            &lease,
            "credential.set",
            json!({"source":"bank-one","value":"synthetic-bank-key"}),
        )
        .await
        .error_for_status()
        .unwrap();
    assert_eq!(reply.headers()["cache-control"], "no-store");
    assert_eq!(
        reply.json::<Value>().await.unwrap(),
        json!({"kind":"value","value":{"configured":true}})
    );
    let accounts: Value = server
        .call(
            &c,
            &lease,
            "accounts.discover",
            json!({"source":"bank-one"}),
        )
        .await
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(accounts["value"][0]["id"], "one");
    server.call(&c,&lease,"connection.configure",json!({"connection":{"id":"bank-one","accounts":[{"id":"one","sourceAccount":"Assets:Bank","defaultCurrency":"GBP"}],"config":{}}})).await.error_for_status().unwrap();
    server
        .call(
            &c,
            &lease,
            "account.sync",
            json!({"source":"bank-one","account":"one"}),
        )
        .await
        .error_for_status()
        .unwrap();
    server.stop().await;
    let server = Running::start(root.path(), id, true, true).await;
    let c = server.attach(id, true).await;
    server.trust(&c).await;
    assert_eq!(
        server
            .call(
                &c,
                &lease,
                "snapshot.page",
                json!({"collection":"transactions"})
            )
            .await
            .status(),
        403
    );
    let lease = server.open(&c).await;
    let page: Value = server
        .call(
            &c,
            &lease,
            "snapshot.page",
            json!({"collection":"transactions"}),
        )
        .await
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(page["value"]["total"], 1);
    let status: Value = server
        .call(
            &c,
            &lease,
            "credential.status",
            json!({"source":"bank-one"}),
        )
        .await
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(status["value"], json!({"configured":true}));
    let record = fs::read_to_string(
        root.path()
            .join("vault/.lapis/beancount/project-one/state.json"),
    )
    .unwrap();
    assert!(!record.contains("synthetic-bank-key"));
    server.stop().await;
    let locked = Running::start(root.path(), id, true, false).await;
    let c = locked.attach(id, true).await;
    locked.trust(&c).await;
    let lease = locked.open(&c).await;
    let reply = locked
        .call(
            &c,
            &lease,
            "accounts.discover",
            json!({"source":"bank-one"}),
        )
        .await;
    assert!(!reply.status().is_success());
    assert!(!reply.text().await.unwrap().contains("synthetic-bank-key"));
    locked.stop().await;
}
