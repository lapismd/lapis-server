//! SRV-HST-030: owner-added Rex hosts reached through an embedded SSH client.
//!
//! An in-process russh server stands in for the host: it answers
//! `rex server start --json` with the fake Rex socket and carries
//! `direct-streamlocal` channels to it, as OpenSSH's `sshd` does.
use base64::Engine as _;
use lapis_app_protocol::{ClientDescriptor, PROTOCOL_MAJOR};
use lapis_server::{
    config::{Config, VaultConfig},
    credentials::{CredentialKey, CredentialStore},
    host::Host,
    http::{Authentication, router},
};
use reqwest::StatusCode;
use rex_client::{
    snapshot::{TAG_FINISH, encode_snapshot},
    testkit::{FakeReply, FakeRex, FakeStreamEnd, FakeStreamScript},
};
use russh::{
    Channel, ChannelId,
    keys::{
        PrivateKey, PublicKey,
        ssh_key::private::{Ed25519Keypair, KeypairData},
    },
    server::{self, Auth, Msg, Session, VerifiedPublicKey},
};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};
use uuid::Uuid;

const TOKEN: &str = "rex-hosts-qualification-owner-token-0123";
const SESSION: &str = "session:s";
const USER: &str = "rex";

fn key(seed: u8) -> PrivateKey {
    PrivateKey::new(
        KeypairData::Ed25519(Ed25519Keypair::from_seed(&[seed; 32])),
        "test",
    )
    .unwrap()
}

fn view(revision: u64) -> Value {
    json!({
        "revision": revision, "session_id": SESSION, "label": "work", "active_window_id": "window:w",
        "windows": [{
            "window_id": "window:w", "label": "main", "focused_block_id": "block:1",
            "layers": [{"layer_id": "layer:t", "kind": "tiled", "bounds": [0, 0, 1, 1],
                "layout": {"rect": [0, 0, 1, 1], "block_id": "block:1"},
                "blocks": [{"block_id": "block:1", "label": "shell", "creator_name": "com.superlogical.terminal",
                            "host_id": "host:remote", "owner": "client:fake"}]}]
        }]
    })
}

fn fake_rex() -> FakeRex {
    let rex = FakeRex::new();
    rex.on_request(|method, _| {
        FakeReply::Ok(match method {
            "server.status" => json!({"pid": 1, "instance_id": "i", "host_id": "host:remote",
                                      "session_count": 1, "api_revision": 18, "api_min_revision": 7}),
            "session.attach_all" => json!({"sessions": [{"session_id": SESSION, "label": "work"}]}),
            "session.list_clients" => json!({"clients": []}),
            "session.attach" => json!({"client_id": "client:fake", "view": view(3)}),
            "session.view" => view(3),
            "data.connect" => json!({"ticket": "AQEBAQEBAQEBAQEBAQEBAQ", "expires_in_ms": 60000}),
            "com.superlogical.terminal.format" => json!({"content": "SCREEN"}),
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
}

/// What the test SSH server accepts and where it forwards.
#[derive(Clone)]
struct Sshd {
    host_key: Arc<Mutex<PrivateKey>>,
    authorized: Arc<Mutex<Vec<PublicKey>>>,
    rex_socket: PathBuf,
    execs: Arc<Mutex<Vec<String>>>,
    forwards: Arc<Mutex<Vec<String>>>,
}

struct Connection {
    sshd: Sshd,
    channels: HashMap<ChannelId, Channel<Msg>>,
}

impl server::Handler for Connection {
    type Error = russh::Error;

    async fn auth_publickey_offered(
        &mut self,
        user: &str,
        offer: server::PublicKeyOffer<'_>,
    ) -> Result<Auth, Self::Error> {
        self.auth_publickey_check(user, offer.public_key)
    }

    async fn auth_publickey(
        &mut self,
        user: &str,
        key: VerifiedPublicKey<'_>,
    ) -> Result<Auth, Self::Error> {
        self.auth_publickey_check(user, key.public_key)
    }

    async fn channel_open_session(
        &mut self,
        channel: Channel<Msg>,
        reply: server::ChannelOpenHandle,
        _: &mut Session,
    ) -> Result<(), Self::Error> {
        self.channels.insert(channel.id(), channel);
        reply.accept().await;
        Ok(())
    }

    async fn exec_request(
        &mut self,
        channel: ChannelId,
        data: &[u8],
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        let command = String::from_utf8_lossy(data).into_owned();
        self.sshd.execs.lock().unwrap().push(command.clone());
        session.channel_success(channel)?;
        if command == "rex server start --json" {
            let reply = json!({"endpoint": format!("unix://{}", self.sshd.rex_socket.display())});
            session.data(channel, reply.to_string().into_bytes())?;
            session.exit_status_request(channel, 0)?;
        } else {
            session.exit_status_request(channel, 127)?;
        }
        session.eof(channel)?;
        session.close(channel)?;
        Ok(())
    }

    async fn channel_open_direct_streamlocal(
        &mut self,
        channel: Channel<Msg>,
        socket_path: &str,
        reply: server::ChannelOpenHandle,
        _: &mut Session,
    ) -> Result<(), Self::Error> {
        self.sshd
            .forwards
            .lock()
            .unwrap()
            .push(socket_path.to_owned());
        let Ok(mut local) = tokio::net::UnixStream::connect(socket_path).await else {
            return Ok(());
        };
        reply.accept().await;
        tokio::spawn(async move {
            let mut remote = channel.into_stream();
            let _ = tokio::io::copy_bidirectional(&mut local, &mut remote).await;
        });
        Ok(())
    }
}

impl Connection {
    fn auth_publickey_check(&self, user: &str, key: &PublicKey) -> Result<Auth, russh::Error> {
        let known = self
            .sshd
            .authorized
            .lock()
            .unwrap()
            .iter()
            .any(|authorized| authorized.key_data() == key.key_data());
        Ok(if user == USER && known {
            Auth::Accept
        } else {
            Auth::reject()
        })
    }
}

impl Sshd {
    /// Serves SSH on loopback; each connection reads the current host key.
    async fn start(rex_socket: PathBuf) -> (Self, u16) {
        let sshd = Self {
            host_key: Arc::new(Mutex::new(key(9))),
            authorized: Arc::default(),
            rex_socket,
            execs: Arc::default(),
            forwards: Arc::default(),
        };
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let serving = sshd.clone();
        tokio::spawn(async move {
            while let Ok((socket, _)) = listener.accept().await {
                let config = Arc::new(server::Config {
                    keys: vec![serving.host_key.lock().unwrap().clone()],
                    auth_rejection_time: std::time::Duration::from_millis(10),
                    auth_rejection_time_initial: Some(std::time::Duration::ZERO),
                    ..Default::default()
                });
                let connection = Connection {
                    sshd: serving.clone(),
                    channels: HashMap::new(),
                };
                tokio::spawn(async move {
                    if let Ok(running) = server::run_stream(config, socket, connection).await {
                        let _ = running.await;
                    }
                });
            }
        });
        (sshd, port)
    }

    fn authorize(&self, openssh: &str) {
        self.authorized
            .lock()
            .unwrap()
            .push(PublicKey::from_openssh(openssh).unwrap());
    }
}

struct Fixture {
    _root: tempfile::TempDir,
    vault: Uuid,
    base: String,
    client: reqwest::Client,
    server: tokio::task::JoinHandle<()>,
}

fn credential_key() -> CredentialKey {
    CredentialKey::from_base64(
        base64::engine::general_purpose::STANDARD
            .encode([5u8; 32])
            .as_bytes(),
    )
    .unwrap()
}

impl Fixture {
    /// A server whose custody lives in `custody`, or none when absent.
    async fn start(custody: Option<(&Path, Uuid)>) -> Self {
        let root = tempfile::tempdir().unwrap();
        let vault = Uuid::new_v4();
        let mut host = Host::new(Config {
            vaults: vec![VaultConfig {
                id: vault,
                name: "Vault".into(),
                root: root.path().into(),
            }],
        })
        .unwrap();
        if let Some((parent, installation)) = custody {
            use std::os::unix::fs::PermissionsExt as _;
            let directory = &parent.join("private");
            if !directory.exists() {
                std::fs::create_dir(directory).unwrap();
                std::fs::set_permissions(directory, std::fs::Permissions::from_mode(0o700))
                    .unwrap();
            }
            let store =
                CredentialStore::open_with_key(directory, installation, Some(&credential_key()));
            assert!(store.available(), "custody opens");
            host = host.with_credential_custody(Arc::new(store), Uuid::from_u128(1));
        }
        let app = router(
            Arc::new(host),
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
            _root: root,
            vault,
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

    async fn attach(&self) -> Uuid {
        let descriptor: ClientDescriptor = self
            .authorize(self.client.post(format!(
                "{}/api/v3/vaults/{}/clients",
                self.base, self.vault
            )))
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

    async fn post(&self, path: &str, command: Value) -> (StatusCode, Value, String) {
        let response = self
            .authorize(self.client.post(format!("{}{path}", self.base)))
            .json(&command)
            .send()
            .await
            .unwrap();
        let status = response.status();
        let body = response.text().await.unwrap_or_default();
        (
            status,
            serde_json::from_str(&body).unwrap_or(Value::Null),
            body,
        )
    }

    async fn hosts(&self, client: Uuid, command: Value) -> (StatusCode, Value, String) {
        self.post(
            &format!("/api/v3/clients/{client}/terminal/rex-hosts"),
            command,
        )
        .await
    }

    async fn mux(&self, client: Uuid, host: Uuid, command: Value) -> (StatusCode, Value) {
        let (status, value, _) = self
            .post(
                &format!("/api/v3/clients/{client}/terminal/mux?host={host}"),
                command,
            )
            .await;
        (status, value)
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

    async fn add(&self, client: Uuid, port: u16, key: Value) -> Value {
        let (status, value, body) = self
            .hosts(
                client,
                json!({"kind": "add", "label": "Build box", "hostname": "127.0.0.1",
                       "port": port, "username": USER, "remote_socket": null, "key": key}),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        value["host"].clone()
    }

    /// Probes and trusts the presented key, returning the fingerprint.
    async fn trust(&self, client: Uuid, host: &str) -> String {
        let (status, value, body) = self
            .hosts(client, json!({"kind": "probe", "host_id": host}))
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        let fingerprint = value["fingerprint"].as_str().unwrap().to_owned();
        let (status, _, body) = self
            .hosts(
                client,
                json!({"kind": "trust", "host_id": host, "fingerprint": fingerprint}),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        fingerprint
    }

    async fn connect(&self, client: Uuid, host: &str) -> Value {
        let (status, value, body) = self
            .hosts(client, json!({"kind": "connect", "host_id": host}))
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        value["host"]["status"].clone()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        self.server.abort();
    }
}

async fn serve_rex() -> (tempfile::TempDir, PathBuf, FakeRex) {
    let directory = tempfile::tempdir().unwrap();
    let socket = directory.path().join("server.sock");
    let rex = fake_rex();
    rex.serve_unix(&socket).await.unwrap();
    (directory, socket, rex)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_trusted_host_is_mirrored_over_ssh() {
    let (_rex_dir, rex_socket, rex) = serve_rex().await;
    let (sshd, port) = Sshd::start(rex_socket.clone()).await;
    let custody = tempfile::tempdir().unwrap();
    let f = Fixture::start(Some((custody.path(), Uuid::from_u128(7)))).await;
    let client = f.attach().await;

    let host = f.add(client, port, json!({"kind": "generate"})).await;
    let id = host["host_id"].as_str().unwrap().to_owned();
    let public_key = host["public_key"].as_str().unwrap().to_owned();
    assert!(public_key.starts_with("ssh-ed25519 "), "{public_key}");
    assert_eq!(host["status"]["problem"], "host_key_unknown");
    sshd.authorize(&public_key);

    // Nothing connects before the owner trusts the host key.
    let host_id: Uuid = id.parse().unwrap();
    let (status, _) = f
        .mux(client, host_id, json!({"kind": "list_sessions"}))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _, _) = f
        .hosts(
            client,
            json!({"kind": "trust", "host_id": id, "fingerprint": "SHA256:made-up"}),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "trust needs a probe");
    let fingerprint = f.trust(client, &id).await;
    assert!(fingerprint.starts_with("SHA256:"), "{fingerprint}");

    let status = f.connect(client, &id).await;
    assert_eq!(
        status,
        json!({"connected": true, "rex_host_id": "host:remote"})
    );
    assert_eq!(
        *sshd.execs.lock().unwrap(),
        ["rex server start --json"],
        "the remote socket is discovered"
    );
    let forwards = sshd.forwards.lock().unwrap().clone();
    assert!(
        !forwards.is_empty() && forwards.iter().all(|path| Path::new(path) == rex_socket),
        "Rex is reached only through streamlocal channels: {forwards:?}"
    );

    let (status, value) = f.mux(client, host_id, json!({"kind": "status"})).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(value["location"], "forwarded");
    assert_eq!(value["host_id"], "host:remote");
    let (status, value) = f
        .mux(client, host_id, json!({"kind": "list_sessions"}))
        .await;
    assert_eq!(status, StatusCode::OK, "{value}");
    assert_eq!(value["sessions"][0]["sessionId"], SESSION);
    let (status, _) = f
        .mux(client, host_id, json!({"kind": "create_session", "label": "x", "cwd": "work", "cols": null, "rows": null}))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "a host takes no cwd");
    let (status, value) = f
        .mux(
            client,
            host_id,
            json!({"kind": "attach", "session_id": SESSION}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{value}");
    let stream = value["view"]["panes"]["block:1"]["streamId"]
        .as_str()
        .unwrap()
        .to_owned();
    // The server's own Rex is disabled and stays separate.
    let (status, _, _) = f
        .post(
            &format!("/api/v3/clients/{client}/terminal/mux"),
            json!({"kind": "view", "session_id": SESSION}),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, body) = f
        .sse(client, &format!("output?streams={stream}:0&host={host_id}"))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        body.contains(&format!("\"stream_id\":\"{stream}\"")),
        "{body}"
    );
    let (status, body) = f.sse(client, &format!("events?host={host_id}")).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(!rex.hellos().is_empty());

    // Listing never returns a private key.
    let (status, value, body) = f.hosts(client, json!({"kind": "list"})).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(value["hosts"][0]["fingerprint"], json!(fingerprint));
    assert!(!body.contains("PRIVATE KEY"), "{body}");

    // Removing the host closes its mirror and forgets it.
    let (status, _, _) = f
        .hosts(client, json!({"kind": "remove", "host_id": id}))
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = f
        .mux(
            client,
            host_id,
            json!({"kind": "view", "session_id": SESSION}),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (_, value, _) = f.hosts(client, json!({"kind": "list"})).await;
    assert_eq!(value["hosts"], json!([]));
}

#[tokio::test(flavor = "multi_thread")]
async fn host_problems_are_fixed_codes() {
    let (_rex_dir, rex_socket, _rex) = serve_rex().await;
    let (sshd, port) = Sshd::start(rex_socket).await;
    let custody = tempfile::tempdir().unwrap();
    let f = Fixture::start(Some((custody.path(), Uuid::from_u128(7)))).await;
    let client = f.attach().await;

    // An imported key the host does not authorize.
    let imported = key(3)
        .to_openssh(russh::keys::ssh_key::LineEnding::LF)
        .unwrap()
        .to_string();
    let host = f
        .add(
            client,
            port,
            json!({"kind": "import", "private_key": imported}),
        )
        .await;
    let id = host["host_id"].as_str().unwrap().to_owned();
    assert_eq!(
        host["public_key"],
        json!(key(3).public_key().to_openssh().unwrap())
    );
    f.trust(client, &id).await;
    assert_eq!(
        f.connect(client, &id).await,
        json!({"connected": false, "problem": "auth_failed"})
    );

    // A host that presents another key refuses to connect.
    let other = f.add(client, port, json!({"kind": "generate"})).await;
    let other_id = other["host_id"].as_str().unwrap().to_owned();
    sshd.authorize(other["public_key"].as_str().unwrap());
    f.trust(client, &other_id).await;
    *sshd.host_key.lock().unwrap() = key(10);
    assert_eq!(
        f.connect(client, &other_id).await,
        json!({"connected": false, "problem": "host_key_changed"})
    );

    // Moving a host drops its trusted key.
    let (status, value, _) = f
        .hosts(client, json!({"kind": "update", "host_id": other_id, "label": null,
                              "hostname": null, "port": 2222, "username": null, "remote_socket": null}))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(value["host"].get("fingerprint").is_none(), "{value}");
    assert_eq!(value["host"]["status"]["problem"], "host_key_unknown");

    // A closed port reads as unreachable when probed.
    let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let closed_port = closed.local_addr().unwrap().port();
    drop(closed);
    let gone = f
        .add(client, closed_port, json!({"kind": "generate"}))
        .await;
    let (_, value, _) = f
        .hosts(client, json!({"kind": "probe", "host_id": gone["host_id"]}))
        .await;
    assert_eq!(value, json!({"kind": "probe", "problem": "unreachable"}));

    // Encrypted or malformed keys and bad targets are refused.
    for command in [
        json!({"kind": "add", "label": "x", "hostname": "-oProxyCommand=x", "port": null,
               "username": USER, "remote_socket": null, "key": {"kind": "generate"}}),
        json!({"kind": "add", "label": "x", "hostname": "h", "port": null,
               "username": USER, "remote_socket": "relative.sock", "key": {"kind": "generate"}}),
        json!({"kind": "add", "label": "x", "hostname": "h", "port": null,
               "username": USER, "remote_socket": null, "key": {"kind": "import", "private_key": "nope"}}),
    ] {
        assert_eq!(f.hosts(client, command).await.0, StatusCode::BAD_REQUEST);
    }
    let (status, _) = f
        .mux(client, Uuid::new_v4(), json!({"kind": "list_sessions"}))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "an unknown host");
}

#[tokio::test(flavor = "multi_thread")]
async fn hosts_live_only_in_unlocked_custody() {
    let custody = tempfile::tempdir().unwrap();
    let installation = Uuid::from_u128(7);
    {
        let f = Fixture::start(Some((custody.path(), installation))).await;
        let client = f.attach().await;
        f.add(client, 22, json!({"kind": "generate"})).await;
    }
    // A restart reads the host back from custody.
    let f = Fixture::start(Some((custody.path(), installation))).await;
    let client = f.attach().await;
    let (status, value, _) = f.hosts(client, json!({"kind": "list"})).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(value["hosts"].as_array().unwrap().len(), 1);
    assert_eq!(value["hosts"][0]["label"], "Build box");

    // Without custody, hosts are unavailable.
    let f = Fixture::start(None).await;
    let client = f.attach().await;
    let (status, value, _) = f.hosts(client, json!({"kind": "list"})).await;
    assert_ne!(status, StatusCode::OK, "{value}");
    let (status, _, _) = f
        .hosts(
            client,
            json!({"kind": "add", "label": "x", "hostname": "h", "port": null,
                   "username": USER, "remote_socket": null, "key": {"kind": "generate"}}),
        )
        .await;
    assert_ne!(status, StatusCode::OK);
}
