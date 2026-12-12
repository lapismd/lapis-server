//! SRV-HST-029: optional Rex multiplexer mirroring against the fake Rex Server.
use lapis_app_protocol::{ClientDescriptor, PROTOCOL_MAJOR};
use lapis_server::{
    config::{Config, VaultConfig},
    host::Host,
    http::{Authentication, router},
};
use lapis_terminal_rex::{ClientInfo, RexProvider};
use reqwest::StatusCode;
use rex_client::{
    snapshot::{TAG_FINISH, encode_snapshot},
    testkit::{FakeReply, FakeRex, FakeStreamEnd, FakeStreamScript, UnixForward, session_event},
};
use serde_json::{Value, json};
use std::sync::Arc;
use uuid::Uuid;

const TOKEN: &str = "rex-qualification-owner-token-0123456789";
const SESSION: &str = "session:s";

fn view(revision: u64) -> Value {
    json!({
        "revision": revision, "session_id": SESSION, "label": "work", "active_window_id": "window:w",
        "windows": [{
            "window_id": "window:w", "label": "main", "focused_block_id": "block:1",
            "layers": [{"layer_id": "layer:t", "kind": "tiled", "bounds": [0, 0, 1, 1],
                "layout": {"rect": [0, 0, 1, 1], "block_id": "block:1"},
                "blocks": [{"block_id": "block:1", "label": "shell", "creator_name": "com.superlogical.terminal",
                            "host_id": "host:a", "owner": "client:fake"}]}]
        }]
    })
}

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Off,
    /// The fake in memory, as a local Rex.
    Local,
    /// The fake on a Unix socket behind a stand-in for `ssh -L`, reached
    /// through `RexProvider::connect_forwarded`.
    Forwarded,
}

struct Fixture {
    _roots: [tempfile::TempDir; 2],
    /// The private directory holding the forwarded sockets, and the forward.
    _forward: Option<(tempfile::TempDir, UnixForward)>,
    ids: [Uuid; 2],
    rex: Option<FakeRex>,
    base: String,
    client: reqwest::Client,
    server: tokio::task::JoinHandle<()>,
}

impl Fixture {
    async fn start(enabled: bool) -> Self {
        Self::start_in(if enabled { Mode::Local } else { Mode::Off }).await
    }

    async fn start_in(mode: Mode) -> Self {
        let enabled = mode != Mode::Off;
        let roots = [tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap()];
        std::fs::create_dir(roots[0].path().join("work")).unwrap();
        let ids = [Uuid::new_v4(), Uuid::new_v4()];
        let host = Host::new(Config {
            vaults: (0..2)
                .map(|i| VaultConfig {
                    id: ids[i],
                    name: format!("Vault {i}"),
                    root: roots[i].path().into(),
                })
                .collect(),
        })
        .unwrap();
        let rex = enabled.then(|| {
            let rex = FakeRex::new();
            rex.on_request(|method, payload| {
                FakeReply::Ok(match method {
                    "server.status" => json!({"pid": 1, "instance_id": "i", "host_id": "host:a",
                                              "session_count": 1, "api_revision": 18, "api_min_revision": 7}),
                    "session.attach_all" => json!({"sessions": [{"session_id": SESSION, "label": "work"}]}),
                    "session.list_clients" => json!({"clients": []}),
                    "session.new_split" => json!({"block_ids": ["block:2"], "revision": 4}),
                    "session.attach" => json!({"client_id": "client:fake", "view": view(3)}),
                    "session.view" => view(3),
                    "session.own_block" | "session.disown_block" => json!({"blocks": []}),
                    "session.create" => json!({"session_id": "session:new",
                        "initial_windows": [{"window_id": "window:n", "block_ids": ["block:n"], "revision": 1}]}),
                    "data.connect" => json!({"ticket": "AQEBAQEBAQEBAQEBAQEBAQ", "expires_in_ms": 60000}),
                    "block.method" => match payload["method"].as_str() {
                        Some("process") => json!({"last_exit": null,
                            "child": {"pid": 1, "user_id": 0, "name": "login"},
                            "foreground": {"pid": 20, "user_id": 501, "name": "nvim", "path": "/usr/bin/nvim"},
                            "ancestors": [{"pid": 10, "user_id": 501, "name": "zsh"}], "home": "/h"}),
                        Some("program_status") => json!({"records": []}),
                        _ => json!({"title": "notes.md", "owner": {"pid": 20, "name": "nvim"}}),
                    },
                    "com.superlogical.terminal.format" => json!({"content": "SCREEN"}),
                    "com.superlogical.terminal.write" => json!({"bytes_written": payload["args"]["data"].as_str().map_or(0, str::len)}),
                    _ => json!({"revision": 3}),
                })
            });
            let mut data = encode_snapshot(&[(1, b"grid"), (TAG_FINISH, b"")]);
            data.extend_from_slice(b"live");
            rex.register_stream(
                [1; 16],
                FakeStreamScript {
                    token: [7; 16],
                    nonce: 42,
                    retention_ms: 5_000,
                    data,
                    chunk: 8,
                    drop_after: None,
                    end: FakeStreamEnd::Hold,
                },
            );
            rex
        });
        let mut forward = None;
        let host = Arc::new(match &rex {
            Some(rex) if mode == Mode::Forwarded => {
                let dir = tempfile::tempdir().unwrap();
                let remote = dir.path().join("remote.sock");
                rex.serve_unix(&remote).await.unwrap();
                let tunnel = UnixForward::start(&dir.path().join("local.sock"), &remote)
                    .await
                    .unwrap();
                let local = tunnel.path().to_owned();
                forward = Some((dir, tunnel));
                host.with_forwarded_rex(Arc::new(move || RexProvider::connect_forwarded(&local)))
            }
            Some(rex) => {
                let transport = Arc::new(rex.transport());
                host.with_rex(Arc::new(move || {
                    RexProvider::with_transport(
                        transport.clone(),
                        ClientInfo::app("lapis-test", "0"),
                    )
                }))
            }
            None => host,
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
            _roots: roots,
            _forward: forward,
            ids,
            rex,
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

    async fn attach(&self, vault: Uuid) -> Uuid {
        let descriptor: ClientDescriptor = self
            .authorize(
                self.client
                    .post(format!("{}/api/v3/vaults/{vault}/clients", self.base)),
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
        descriptor.client_id
    }

    async fn mux(&self, client: Uuid, command: Value) -> (StatusCode, Value) {
        let response = self
            .authorize(self.client.post(format!(
                "{}/api/v3/clients/{client}/terminal/mux",
                self.base
            )))
            .json(&command)
            .send()
            .await
            .unwrap();
        let status = response.status();
        (status, response.json().await.unwrap_or(Value::Null))
    }

    async fn sse(&self, client: Uuid, path: &str) -> (StatusCode, String) {
        let response = self
            .authorize(self.client.get(format!(
                "{}/api/v3/clients/{client}/terminal/mux/{path}",
                self.base
            )))
            .send()
            .await
            .unwrap();
        let status = response.status();
        (status, response.text().await.unwrap_or_default())
    }

    fn calls(&self, name: &str) -> Vec<Value> {
        self.rex
            .as_ref()
            .unwrap()
            .requests()
            .into_iter()
            .filter(|(method, _)| method == name)
            .map(|(_, payload)| payload)
            .collect()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        self.server.abort();
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn rex_is_disabled_by_default() {
    let f = Fixture::start(false).await;
    let client = f.attach(f.ids[0]).await;
    let (status, value) = f.mux(client, json!({"kind": "status"})).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(value, json!({"kind": "status", "available": false}));
    for command in [
        json!({"kind": "list_sessions"}),
        json!({"kind": "attach", "session_id": SESSION}),
        json!({"kind": "view", "session_id": SESSION}),
    ] {
        let (status, _) = f.mux(client, command).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }
    assert_eq!(f.sse(client, "events").await.0, StatusCode::NOT_FOUND);
}

#[tokio::test(flavor = "multi_thread")]
async fn mux_commands_are_scoped_to_the_attaching_client() {
    let f = Fixture::start(true).await;
    let owner = f.attach(f.ids[0]).await;
    let other = f.attach(f.ids[0]).await;

    let (status, value) = f.mux(owner, json!({"kind": "status"})).await;
    assert_eq!(
        (status, value["available"].clone()),
        (StatusCode::OK, json!(true))
    );
    let (status, value) = f.mux(owner, json!({"kind": "list_sessions"})).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(value["sessions"][0]["sessionId"], SESSION);

    // Only the attaching client reaches the session and its panes.
    let (status, _) = f
        .mux(other, json!({"kind": "view", "session_id": SESSION}))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, value) = f
        .mux(owner, json!({"kind": "attach", "session_id": SESSION}))
        .await;
    assert_eq!(status, StatusCode::OK, "{value}");
    assert_eq!(value["view"]["provider"], "rex");
    let stream = value["view"]["panes"]["block:1"]["streamId"]
        .as_str()
        .unwrap()
        .to_owned();
    let (status, _) = f
        .mux(other, json!({"kind": "view", "session_id": SESSION}))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let move_tab = json!({"kind":"move_window", "session_id":SESSION, "window_id":"window:w", "to_session_id":SESSION, "before_window_id":null});
    assert_eq!(
        f.mux(other, move_tab.clone()).await.0,
        StatusCode::NOT_FOUND
    );
    let mut transfer = move_tab.clone();
    transfer["to_session_id"] = json!("session:unheld");
    assert_eq!(f.mux(owner, transfer).await.0, StatusCode::NOT_FOUND);
    assert!(f.calls("session.transfer_window").is_empty());
    assert_eq!(f.mux(owner, move_tab).await.0, StatusCode::OK);
    assert_eq!(f.calls("session.move_window")[0]["window_id"], "window:w");
    let write = json!({"kind": "write", "stream_id": stream, "data": "ls\r"});
    assert_eq!(f.mux(other, write.clone()).await.0, StatusCode::NOT_FOUND);
    assert_eq!(
        f.sse(other, &format!("output?streams={stream}:0")).await.0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(f.mux(owner, write).await.0, StatusCode::OK);
    // Every followed pane shares one stream; an unknown pane reads as gone.
    let unknown = Uuid::new_v4();
    let (status, body) = f.sse(owner, &format!("output?streams={stream}:0")).await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.contains("event: outputs"), "{body}");
    assert!(
        body.contains(&format!("\"stream_id\":\"{stream}\"")),
        "{body}"
    );
    let (status, body) = f
        .sse(owner, &format!("output?streams={stream}:0,{unknown}:0"))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        body.contains(&format!("{{\"stream_id\":\"{unknown}\",\"output\":null}}")),
        "{body}"
    );
    for query in [
        "",
        "streams=",
        "streams=nope:0",
        &format!("streams={stream}:x"),
        &format!("streams={stream}:0,{stream}:0"),
    ] {
        assert_eq!(
            f.sse(owner, &format!("output?{query}")).await.0,
            StatusCode::BAD_REQUEST,
            "{query}"
        );
    }
    let (status, value) = f
        .mux(
            owner,
            json!({"kind": "split", "session_id": SESSION, "anchor_pane_id": "block:1",
                           "direction": "row", "side": "after", "ratio": null}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{value}");
    let (status, _) = f
        .mux(owner, json!({"kind": "float_pane", "session_id": SESSION, "pane_id": "block:1",
                           "floating": true, "bounds": {"x": 0.1, "y": 0.1, "width": 0.5, "height": 0.5}}))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        f.calls("session.float_block")[0]["bounds"],
        json!([0.1, 0.1, 0.5, 0.5])
    );
    let (status, _) = f
        .mux(
            owner,
            json!({"kind": "rename_session", "session_id": SESSION, "label": "ops"}),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = f
        .mux(
            owner,
            json!({"kind": "rename_window", "session_id": SESSION,
                           "window_id": "window:w", "label": "editor"}),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(f.calls("session.set_label")[0]["label"], "ops");
    let window = &f.calls("session.set_window_label")[0];
    assert_eq!(window["window_id"], "window:w");
    assert_eq!(window["label"], "editor");
}

#[tokio::test(flavor = "multi_thread")]
async fn create_session_resolves_cwd_inside_the_vault() {
    let f = Fixture::start(true).await;
    let client = f.attach(f.ids[0]).await;
    for cwd in ["../escape", "/etc", "missing"] {
        let (status, _) = f
            .mux(client, json!({"kind": "create_session", "label": "new", "cwd": cwd, "cols": null, "rows": null}))
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{cwd}");
    }
    let (status, _) = f
        .mux(
            client,
            json!({"kind": "create_session", "label": null, "cwd": null, "cols": 80, "rows": null}),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(f.calls("session.create").is_empty(), "rejected before Rex");
    let (status, value) = f
        .mux(client, json!({"kind": "create_session", "label": "new", "cwd": "work", "cols": 100, "rows": 30}))
        .await;
    assert_eq!(status, StatusCode::OK, "{value}");
    assert_eq!(value["session"]["sessionId"], "session:new");
    let cwd =
        f.calls("session.create")[0]["initial_windows"][0]["layout"]["block"]["options"]["cwd"]
            .as_str()
            .unwrap()
            .to_owned();
    assert!(cwd.ends_with("/work"), "{cwd}");
    assert!(std::path::Path::new(&cwd).is_absolute());
    let (status, _) = f
        .mux(client, json!({"kind": "create_session", "label": null, "cwd": null, "cols": null, "rows": null, "shell": "/bin/zsh"}))
        .await;
    assert_eq!(
        status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "no shell program option"
    );
}

/// SRV-HST-031: a terminal's program reaches only the client holding its
/// session, in the attach view and as a pane event.
#[tokio::test(flavor = "multi_thread")]
async fn terminal_programs_reach_the_holding_client() {
    let f = Fixture::start(true).await;
    let owner = f.attach(f.ids[0]).await;
    let other = f.attach(f.ids[0]).await;
    let (status, value) = f
        .mux(owner, json!({"kind": "attach", "session_id": SESSION}))
        .await;
    assert_eq!(status, StatusCode::OK, "{value}");
    let program = &value["view"]["panes"]["block:1"]["program"];
    assert_eq!(program["foreground"]["name"], "nvim", "{value}");
    assert_eq!(program["title"], "notes.md");

    f.rex.as_ref().unwrap().emit_event(session_event(
        SESSION,
        "block_event",
        json!({"block_id": "block:1", "creator_name": "com.superlogical.terminal",
               "name": "program_status_changed", "payload": {"id": "", "reason": "set",
               "record": {"state": "blocked", "kind": "permission", "app": "claude-code",
                          "msg": "Allow Bash(ls)?", "updated_at": "2026-12-12T00:00:00Z"}}}),
    ));
    let mut tries = 0;
    let event = loop {
        tries += 1;
        assert!(tries < 50, "no program event reached the holding client");
        let (status, body) = f.sse(owner, "events?cursor=0").await;
        assert_eq!(status, StatusCode::OK);
        let found = body
            .lines()
            .filter_map(|line| line.strip_prefix("data:"))
            .filter_map(|data| serde_json::from_str::<Value>(data.trim()).ok())
            .flat_map(|batch| batch["events"].as_array().cloned().unwrap_or_default())
            .find(|event| event["program"]["statuses"][0]["state"] == "blocked");
        if let Some(event) = found {
            break event;
        }
    };
    assert_eq!(event["session_id"], SESSION);
    assert_eq!(event["pane_id"], "block:1");
    let status = &event["program"]["statuses"][0];
    assert_eq!(status["kind"], "permission", "{event}");
    assert_eq!(status["message"], "Allow Bash(ls)?");
    assert_eq!(event["program"]["foreground"]["name"], "nvim");

    // A client that holds no session sees none of its programs.
    let (status, body) = f.sse(other, "events?cursor=0").await;
    assert_eq!(status, StatusCode::OK);
    assert!(!body.contains("block:1"), "{body}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_session_stays_mirrored_until_its_last_client_releases_it() {
    let f = Fixture::start(true).await;
    let first = f.attach(f.ids[0]).await;
    let second = f.attach(f.ids[0]).await;
    for client in [first, second] {
        let (status, _) = f
            .mux(client, json!({"kind": "attach", "session_id": SESSION}))
            .await;
        assert_eq!(status, StatusCode::OK);
    }
    // Detaching the first client keeps the session for the second.
    let response = f
        .authorize(
            f.client
                .delete(format!("{}/api/v3/clients/{first}", f.base)),
        )
        .send()
        .await
        .unwrap();
    assert!(response.status().is_success());
    assert!(f.calls("session.detach").is_empty());
    assert_eq!(
        f.mux(second, json!({"kind": "view", "session_id": SESSION}))
            .await
            .0,
        StatusCode::OK
    );
    let (status, _) = f
        .mux(second, json!({"kind": "detach", "session_id": SESSION}))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(f.calls("session.detach").len(), 1);
    assert!(f.calls("block.close").is_empty());
    assert!(f.calls("session.close_window").is_empty());
    assert_eq!(
        f.mux(second, json!({"kind": "view", "session_id": SESSION}))
            .await
            .0,
        StatusCode::NOT_FOUND
    );
}

fn fake_rex(dir: &std::path::Path, body: &str) -> std::path::PathBuf {
    use std::os::unix::fs::PermissionsExt as _;
    let path = dir.join("rex");
    std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

#[test]
fn rex_command_starts_the_server_and_reports_its_socket() {
    use lapis_server::host::start_rex_server;
    use std::time::Duration;
    let dir = tempfile::tempdir().unwrap();
    let args = dir.path().join("args");
    let command = fake_rex(
        dir.path(),
        &format!(
            "printf '%s ' \"$@\" > '{}'\nprintf '{{\"endpoint\":\"unix:///data/.local/state/rex/run/server.sock\",\"started\":true}}'",
            args.display()
        ),
    );
    let socket = start_rex_server(&command, Duration::from_secs(5)).unwrap();
    assert_eq!(
        socket,
        std::path::Path::new("/data/.local/state/rex/run/server.sock")
    );
    assert_eq!(
        std::fs::read_to_string(args).unwrap(),
        "server start --json "
    );
}

#[test]
fn rex_command_failures_are_bounded_and_rejected() {
    use lapis_server::host::start_rex_server;
    use std::{io::ErrorKind, time::Duration};
    let dir = tempfile::tempdir().unwrap();
    let failing = fake_rex(dir.path(), "exit 3");
    assert!(start_rex_server(&failing, Duration::from_secs(5)).is_err());
    let tcp = fake_rex(dir.path(), "printf '{\"endpoint\":\"tcp://127.0.0.1:1\"}'");
    assert_eq!(
        start_rex_server(&tcp, Duration::from_secs(5))
            .unwrap_err()
            .kind(),
        ErrorKind::InvalidData
    );
    let hung = fake_rex(dir.path(), "exec sleep 30");
    let started = std::time::Instant::now();
    assert_eq!(
        start_rex_server(&hung, Duration::from_millis(200))
            .unwrap_err()
            .kind(),
        ErrorKind::TimedOut
    );
    assert!(started.elapsed() < Duration::from_secs(5));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_forwarded_rex_is_mirrored_through_its_socket() {
    let f = Fixture::start_in(Mode::Forwarded).await;
    let client = f.attach(f.ids[0]).await;
    let (status, value) = f.mux(client, json!({"kind": "status"})).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        value,
        json!({"kind": "status", "available": true, "location": "forwarded"}),
        "status does not dial Rex"
    );
    let (status, value) = f
        .mux(client, json!({"kind": "attach", "session_id": SESSION}))
        .await;
    assert_eq!(status, StatusCode::OK, "{value}");
    let pane = &value["view"]["panes"]["block:1"];
    assert_eq!(
        pane["remote"], false,
        "a block on the forwarded machine streams"
    );
    assert!(pane["streamId"].is_string());
    let (_, value) = f.mux(client, json!({"kind": "status"})).await;
    assert_eq!(value["host_id"], "host:a");
    assert_eq!(value["window_moves"], true);
    assert_eq!(f.rex.as_ref().unwrap().hellos().len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_forwarded_rex_takes_no_working_directory() {
    let f = Fixture::start_in(Mode::Forwarded).await;
    let client = f.attach(f.ids[0]).await;
    let (status, _) = f
        .mux(client, json!({"kind": "create_session", "label": "new", "cwd": "work", "cols": null, "rows": null}))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(f.calls("session.create").is_empty(), "rejected before Rex");
    let (status, value) = f
        .mux(client, json!({"kind": "create_session", "label": "new", "cwd": null, "cols": null, "rows": null}))
        .await;
    assert_eq!(status, StatusCode::OK, "{value}");
    let options = &f.calls("session.create")[0]["initial_windows"][0]["layout"]["block"]["options"];
    assert!(options.get("cwd").is_none_or(Value::is_null), "{options}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_local_rex_reports_its_location() {
    let f = Fixture::start(true).await;
    let client = f.attach(f.ids[0]).await;
    let (_, value) = f.mux(client, json!({"kind": "status"})).await;
    assert_eq!(
        value,
        json!({"kind": "status", "available": true, "location": "local"})
    );
}
