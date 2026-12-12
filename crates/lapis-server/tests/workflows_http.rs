#![cfg(unix)]
use lapis_app_protocol::{ClientDescriptor, PROTOCOL_MAJOR};
use lapis_server::{
    config::{Config, VaultConfig},
    host::Host,
    http::{Authentication, router},
};
use serde_json::{Value, json};
use std::{sync::Arc, time::Duration};
use uuid::Uuid;

const TOKEN: &str = "workflow-qualification-owner-token-0123456789";

struct Fixture {
    _vault: tempfile::TempDir,
    _profile: tempfile::TempDir,
    id: Uuid,
    base: String,
    client: reqwest::Client,
    server: tokio::task::JoinHandle<()>,
}

impl Fixture {
    async fn start(workflows: bool) -> Self {
        let vault = tempfile::tempdir().unwrap();
        let profile = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(vault.path().join(".lapis/workflows")).unwrap();
        std::fs::write(
            vault.path().join(".lapis/workflows/hello.yml"),
            "name: Hello\non: [manual]\nactions:\n  - id: say\n    run: echo hello-from-workflow\n",
        )
        .unwrap();
        let id = Uuid::new_v4();
        let config = Config {
            vaults: vec![VaultConfig {
                id,
                name: "Vault".into(),
                root: vault.path().into(),
            }],
        };
        let host = Arc::new(if workflows {
            Host::with_workflows(config, profile.path(), Vec::new(), false, None).unwrap()
        } else {
            Host::new(config).unwrap()
        });
        let app = router(
            host,
            Authentication::token(TOKEN).unwrap(),
            "http://localhost",
        )
        .unwrap();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let server = tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });
        Self {
            _vault: vault,
            _profile: profile,
            id,
            base,
            client: reqwest::Client::new(),
            server,
        }
    }

    fn authorize(&self, request: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        request
            .bearer_auth(TOKEN)
            .header("x-lapis-protocol", PROTOCOL_MAJOR)
    }

    async fn attach(&self) -> ClientDescriptor {
        self.authorize(
            self.client
                .post(format!("{}/api/v3/vaults/{}/clients", self.base, self.id)),
        )
        .json(&json!({"protocol_version":PROTOCOL_MAJOR}))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap()
    }

    async fn call(&self, client: Uuid, command: Value) -> reqwest::Response {
        self.authorize(
            self.client
                .post(format!("{}/api/v3/clients/{client}/workflows", self.base)),
        )
        .json(&command)
        .send()
        .await
        .unwrap()
    }

    async fn value(&self, client: Uuid, command: Value) -> Value {
        let response = self.call(client, command).await;
        assert!(response.status().is_success(), "{}", response.status());
        response.json().await.unwrap()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        self.server.abort();
    }
}

#[tokio::test]
async fn an_installation_without_workflows_reports_them_unsupported() {
    let fixture = Fixture::start(false).await;
    let client = fixture.attach().await.client_id;
    let response = fixture.call(client, json!({"kind":"list"})).await;
    assert!(!response.status().is_success());
    let body: Value = response.json().await.unwrap();
    assert!(body.to_string().to_lowercase().contains("unsupported"));
}

#[tokio::test]
async fn an_approved_workflow_runs_and_streams_its_output() {
    let fixture = Fixture::start(true).await;
    let client = fixture.attach().await.client_id;

    let listed = fixture.value(client, json!({"kind":"list"})).await;
    let hello = &listed["workflows"][0];
    assert_eq!(hello["name"], "Hello");
    let fingerprint = hello["fingerprint"].as_str().unwrap().to_string();

    // An unapproved definition must not start.
    let refused = fixture
        .call(client, json!({"kind":"run","workflow":"Hello"}))
        .await;
    let status = refused.status();
    let value: Value = refused.json().await.unwrap_or(Value::Null);
    let skipped = status.is_success() && {
        tokio::time::sleep(Duration::from_millis(300)).await;
        let runs = fixture.value(client, json!({"kind":"runs"})).await;
        runs["runs"][0]["status"] == "skipped"
    };
    assert!(
        !status.is_success() || skipped,
        "unapproved run was not refused: {value}"
    );

    fixture
        .value(
            client,
            json!({"kind":"approve","workflow":"Hello","fingerprint":fingerprint}),
        )
        .await;
    let started = fixture
        .value(client, json!({"kind":"run","workflow":"Hello"}))
        .await;
    let run_id = started["run_id"].as_str().unwrap().to_string();

    let mut output = String::new();
    for _ in 0..100 {
        let page = fixture
            .value(
                client,
                json!({"kind":"evidence","run_id":run_id,"after":0,"limit":100}),
            )
            .await;
        output = page["page"]["evidence"].to_string();
        if page["page"]["finished"] == true {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(output.contains("hello-from-workflow"), "{output}");
    let runs = fixture
        .value(client, json!({"kind":"runs","workflow":"Hello"}))
        .await;
    assert!(
        runs["runs"]
            .as_array()
            .unwrap()
            .iter()
            .any(|run| run["id"] == run_id && run["status"] == "completed")
    );
}

#[tokio::test]
async fn an_unauthenticated_call_is_refused() {
    let fixture = Fixture::start(true).await;
    let client = fixture.attach().await.client_id;
    let response = fixture
        .client
        .post(format!(
            "{}/api/v3/clients/{client}/workflows",
            fixture.base
        ))
        .json(&json!({"kind":"list"}))
        .send()
        .await
        .unwrap();
    assert!(
        response.status() == reqwest::StatusCode::UNAUTHORIZED
            || response.status() == reqwest::StatusCode::FORBIDDEN,
        "{}",
        response.status()
    );
}

#[tokio::test]
async fn a_tasks_action_registers_against_the_hosts_native_operations() {
    let fixture = Fixture::start(true).await;
    let client = fixture.attach().await.client_id;
    let action = |operation: &str| {
        json!({"kind":"register_plugin_actions","actions":[{
            "plugin_id":"tasks","id":"tasks.list","operation":operation,"title":"List tasks",
            "input":{"view":{"type":"string"},"limit":{"type":"number"}}}]})
    };
    fixture.value(client, action("list")).await;
    let accepted = fixture
        .value(client, json!({"kind":"plugin_actions"}))
        .await;
    assert_eq!(accepted["actions"][0]["id"], "tasks.list", "{accepted}");
    // An operation the host does not offer is refused, not accepted.
    fixture.value(client, action("no-such-operation")).await;
    let accepted = fixture
        .value(client, json!({"kind":"plugin_actions"}))
        .await;
    assert_eq!(
        accepted["actions"].as_array().unwrap().len(),
        0,
        "{accepted}"
    );
}
