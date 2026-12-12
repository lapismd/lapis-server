//! SRV-HST-031 against a real Rex Server: an OSC 7501 report a shell prints
//! reaches the hosted client as a pane program event. Ignored unless
//! `REX_LIVE=1`; it uses `REX_SERVER` or Rex's default socket and destroys the
//! session it creates.
use lapis_app_protocol::{ClientDescriptor, PROTOCOL_MAJOR};
use lapis_server::{
    config::{Config, VaultConfig},
    host::Host,
    http::{Authentication, router},
};
use lapis_terminal_rex::RexProvider;
use rex_client::{
    ClientInfo, ControlConnection, ControlOptions, UnixTransport, socket_path::default_socket_path,
};
use serde_json::{Value, json};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use uuid::Uuid;

const TOKEN: &str = "rex-live-qualification-owner-token-0123456789";

struct Live {
    base: String,
    client: reqwest::Client,
}

impl Live {
    fn request(&self, request: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        request
            .bearer_auth(TOKEN)
            .header("x-lapis-protocol", PROTOCOL_MAJOR)
    }

    async fn mux(&self, client: Uuid, command: Value) -> Value {
        let response = self
            .request(self.client.post(format!(
                "{}/api/v3/clients/{client}/terminal/mux",
                self.base
            )))
            .json(&command)
            .send()
            .await
            .unwrap();
        let status = response.status();
        let value: Value = response.json().await.unwrap_or(Value::Null);
        assert!(status.is_success(), "{command}: {status} {value}");
        value
    }

    async fn events(&self, client: Uuid, cursor: u64) -> (u64, Vec<Value>) {
        let body = self
            .request(self.client.get(format!(
                "{}/api/v3/clients/{client}/terminal/mux/events?cursor={cursor}",
                self.base
            )))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .text()
            .await
            .unwrap();
        let mut next = cursor;
        let mut events = Vec::new();
        for batch in body
            .lines()
            .filter_map(|line| line.strip_prefix("data:"))
            .filter_map(|data| serde_json::from_str::<Value>(data.trim()).ok())
        {
            next = next.max(batch["cursor"].as_u64().unwrap_or(next));
            events.extend(batch["events"].as_array().cloned().unwrap_or_default());
        }
        (next, events)
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs a real Rex Server; set REX_LIVE=1"]
async fn live_program_status_reaches_the_hosted_client() {
    if std::env::var("REX_LIVE").as_deref() != Ok("1") {
        return;
    }
    let socket = default_socket_path().expect("REX_SERVER or the default socket");
    let root = tempfile::tempdir().unwrap();
    let vault = Uuid::new_v4();
    let host = Host::new(Config {
        vaults: vec![VaultConfig {
            id: vault,
            name: "Live".into(),
            root: root.path().into(),
        }],
    })
    .unwrap();
    let provider_socket = socket.clone();
    let host = Arc::new(host.with_rex(Arc::new(move || RexProvider::connect(&provider_socket))));
    let app = router(
        host,
        Authentication::token(TOKEN).unwrap(),
        "http://localhost",
    )
    .unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let live = Live {
        base: format!("http://{}", listener.local_addr().unwrap()),
        client: reqwest::Client::new(),
    };
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

    let descriptor: ClientDescriptor = live
        .request(
            live.client
                .post(format!("{}/api/v3/vaults/{vault}/clients", live.base)),
        )
        .json(&json!({"protocol_version": PROTOCOL_MAJOR}))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    let client = descriptor.client_id;
    let label = format!("lapis-server-live-status-{}", std::process::id());
    let created = live
        .mux(
            client,
            json!({"kind": "create_session", "label": label, "cwd": null, "cols": null, "rows": null}),
        )
        .await;
    let session = created["session"]["sessionId"].as_str().unwrap().to_owned();
    let attached = live
        .mux(client, json!({"kind": "attach", "session_id": session}))
        .await;
    let (pane, stream) = attached["view"]["panes"]
        .as_object()
        .unwrap()
        .iter()
        .find_map(|(id, pane)| Some((id.clone(), pane["streamId"].as_str()?.to_owned())))
        .expect("a terminal pane with a stream");
    let (mut cursor, _) = live.events(client, 0).await;

    // "Lapis live" in base64.
    live.mux(
        client,
        json!({"kind": "write", "stream_id": stream,
               "data": "printf '\\033]7501;state=blocked:kind=question:app=lapis-live:msg=TGFwaXMgbGl2ZQ==\\033\\\\'\r"}),
    )
    .await;
    let deadline = Instant::now() + Duration::from_secs(20);
    let event = 'found: loop {
        assert!(Instant::now() < deadline, "no program event in time");
        let (next, events) = live.events(client, cursor).await;
        cursor = next;
        for event in events {
            let reported = event["program"]["statuses"]
                .as_array()
                .is_some_and(|statuses| statuses.iter().any(|s| s["app"] == "lapis-live"));
            if event["session_id"] == session.as_str() && reported {
                break 'found event;
            }
        }
    };
    assert_eq!(event["pane_id"], pane.as_str());
    let status = event["program"]["statuses"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["app"] == "lapis-live")
        .unwrap()
        .clone();
    assert_eq!(status["state"], "blocked", "{event}");
    assert_eq!(status["kind"], "question");
    assert_eq!(status["message"], "Lapis live");
    let view = live
        .mux(client, json!({"kind": "view", "session_id": session}))
        .await;
    assert_eq!(
        view["view"]["panes"][&pane]["program"]["statuses"][0]["app"], "lapis-live",
        "{view}"
    );

    let (control, _events) = ControlConnection::connect(
        &UnixTransport::new(socket),
        ControlOptions::new(ClientInfo::app("lapis-server-live-test", "0")),
    )
    .await
    .unwrap();
    control.session_attach(&session).await.unwrap();
    control
        .call_value("session.destroy", json!({ "session_id": session }))
        .await
        .unwrap();
    control.close().await;
    server.abort();
}
