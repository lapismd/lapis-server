#![cfg(not(any(target_os = "android", target_os = "ios")))]
//! SRV-OAUTH-001–004 with a fake provider: no request leaves the process.

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use lapis_app_core::plugin_oauth::{
    AttemptState, ConnectionStore, HttpRequest, HttpResponse, MemoryConnectionStore, OAuthHttp,
    PluginOAuth, PluginOAuthCommand as C, PluginOAuthReply as R, Provider, derive_key,
};
use lapis_app_protocol::{ErrorCode, ServiceError};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashMap},
    sync::{
        Arc, Mutex,
        atomic::{AtomicI64, AtomicU32, Ordering},
    },
};
use uuid::Uuid;
use zeroize::Zeroizing;

const READ: &str = "https://www.googleapis.com/auth/contacts.readonly";
const PEOPLE: &str = "https://people.googleapis.com/v1/people/me/connections";

type Sent = (String, String, HashMap<String, String>, String);

#[derive(Default)]
struct Fake {
    requests: Mutex<Vec<Sent>>,
    issued: AtomicU32,
    /// Access tokens the resource server accepts.
    valid: Mutex<Vec<String>>,
    expires_in: AtomicI64,
}

impl Fake {
    fn form(body: &str) -> HashMap<String, String> {
        url::form_urlencoded::parse(body.as_bytes())
            .into_owned()
            .collect()
    }
    fn sent(&self, url: &str) -> Vec<(HashMap<String, String>, String)> {
        self.requests
            .lock()
            .unwrap()
            .iter()
            .filter(|(_, u, _, _)| u.starts_with(url))
            .map(|(_, _, h, b)| (h.clone(), b.clone()))
            .collect()
    }
    fn json(status: u16, value: serde_json::Value) -> HttpResponse {
        HttpResponse {
            status,
            headers: vec![("content-type".into(), "application/json".into())],
            body: serde_json::to_vec(&value).unwrap(),
        }
    }
}

#[async_trait::async_trait]
impl OAuthHttp for Fake {
    async fn send(&self, request: HttpRequest) -> Result<HttpResponse, ServiceError> {
        let headers: HashMap<_, _> = request.headers.iter().cloned().collect();
        let body = String::from_utf8(request.body.clone().unwrap_or_default()).unwrap();
        self.requests.lock().unwrap().push((
            request.method.clone(),
            request.url.clone(),
            headers.clone(),
            body.clone(),
        ));
        let bearer = headers
            .get("authorization")
            .and_then(|v| v.strip_prefix("Bearer "))
            .unwrap_or_default()
            .to_owned();
        Ok(match request.url.as_str() {
            "https://oauth2.example/token" => {
                let form = Self::form(&body);
                assert_eq!(form["client_id"], "client-id");
                assert_eq!(form["client_secret"], "client-secret");
                let ok = match form["grant_type"].as_str() {
                    "authorization_code" => form["code"] == "good-code",
                    "refresh_token" => form["refresh_token"] == "refresh-1",
                    _ => false,
                };
                if !ok {
                    return Ok(Self::json(
                        400,
                        serde_json::json!({"error":"invalid_grant"}),
                    ));
                }
                let n = self.issued.fetch_add(1, Ordering::SeqCst) + 1;
                let access = format!("access-{n}");
                self.valid.lock().unwrap().push(access.clone());
                let mut reply = serde_json::json!({
                    "access_token": access,
                    "expires_in": self.expires_in.load(Ordering::SeqCst),
                });
                if form["grant_type"] == "authorization_code" {
                    reply["refresh_token"] = "refresh-1".into();
                }
                Self::json(200, reply)
            }
            "https://oauth2.example/userinfo" if self.valid.lock().unwrap().contains(&bearer) => {
                Self::json(
                    200,
                    serde_json::json!({"sub":"account-1","email":"a@example.com"}),
                )
            }
            "https://oauth2.example/revoke" => Self::json(200, serde_json::json!({})),
            url if url.starts_with("https://people.googleapis.com/") => {
                if self.valid.lock().unwrap().contains(&bearer) {
                    HttpResponse {
                        status: 200,
                        headers: vec![
                            ("Content-Type".into(), "application/json".into()),
                            ("Set-Cookie".into(), "tracking=1".into()),
                        ],
                        body: br#"{"connections":[]}"#.to_vec(),
                    }
                } else {
                    Self::json(401, serde_json::json!({"error":"unauthenticated"}))
                }
            }
            _ => Self::json(404, serde_json::json!({})),
        })
    }
}

fn provider() -> Provider {
    let mut google = Provider::google(
        "client-id".into(),
        Zeroizing::new("client-secret".into()),
        vec!["contacts".into()],
    );
    google.token_url = "https://oauth2.example/token".into();
    google.userinfo_url = "https://oauth2.example/userinfo".into();
    google.revoke_url = Some("https://oauth2.example/revoke".into());
    google
}

struct Rig {
    oauth: PluginOAuth,
    fake: Arc<Fake>,
    store: Arc<MemoryConnectionStore>,
    clock: Arc<AtomicI64>,
    vault: Uuid,
    client: Uuid,
}

fn rig() -> Rig {
    let fake = Arc::new(Fake::default());
    fake.expires_in.store(3600, Ordering::SeqCst);
    let store = Arc::new(MemoryConnectionStore::default());
    let clock = Arc::new(AtomicI64::new(1_000_000));
    let time = clock.clone();
    let oauth = PluginOAuth::new(
        vec![provider()],
        "https://lapis.example/plugin-oauth/callback".into(),
        fake.clone(),
        store.clone(),
        &derive_key(&[7; 32]),
    )
    .with_clock(move || time.load(Ordering::SeqCst));
    Rig {
        oauth,
        fake,
        store,
        clock,
        vault: Uuid::new_v4(),
        client: Uuid::new_v4(),
    }
}

impl Rig {
    async fn call(&self, command: C) -> Result<R, ServiceError> {
        self.oauth.call(self.vault, self.client, command).await
    }
    async fn start(&self) -> (Uuid, url::Url) {
        match self
            .call(C::Start {
                plugin: "contacts".into(),
                provider: "google".into(),
                scopes: vec![READ.into()],
            })
            .await
            .unwrap()
        {
            R::Started { attempt, url } => (attempt, url::Url::parse(&url).unwrap()),
            other => panic!("{other:?}"),
        }
    }
    async fn connect(&self) -> Uuid {
        let (attempt, url) = self.start().await;
        let state = query(&url, "state");
        let summary = self
            .oauth
            .complete(Some(&state), Some("good-code"), None)
            .await
            .unwrap();
        match self
            .call(C::Attempt {
                plugin: "contacts".into(),
                attempt,
            })
            .await
            .unwrap()
        {
            R::Attempt {
                status: AttemptState::Connected,
                connection: Some(connection),
                ..
            } => assert_eq!(connection, summary),
            other => panic!("{other:?}"),
        }
        summary.id
    }
    async fn fetch(&self, connection: Uuid, url: &str) -> Result<R, ServiceError> {
        self.call(C::Fetch {
            plugin: "contacts".into(),
            connection,
            url: url.into(),
            method: None,
            headers: BTreeMap::new(),
            body: None,
        })
        .await
    }
}

fn query(url: &url::Url, name: &str) -> String {
    url.query_pairs()
        .find(|(n, _)| n == name)
        .map(|(_, v)| v.into_owned())
        .unwrap_or_default()
}

#[tokio::test]
async fn consent_uses_pkce_state_and_admitted_scopes_only() {
    let rig = rig();
    let (_, url) = rig.start().await;
    assert_eq!(
        url.origin().ascii_serialization(),
        "https://accounts.google.com"
    );
    assert_eq!(query(&url, "client_id"), "client-id");
    assert_eq!(query(&url, "code_challenge_method"), "S256");
    assert_eq!(
        query(&url, "redirect_uri"),
        "https://lapis.example/plugin-oauth/callback"
    );
    assert_eq!(query(&url, "scope"), format!("openid email {READ}"));
    assert_eq!(query(&url, "access_type"), "offline");
    assert!(query(&url, "state").len() >= 43);
    assert!(!url.as_str().contains("client-secret"));

    for (plugin, provider, scope) in [
        ("tasks", "google", READ),
        ("contacts", "github", READ),
        (
            "contacts",
            "google",
            "https://www.googleapis.com/auth/drive",
        ),
    ] {
        let error = rig
            .call(C::Start {
                plugin: plugin.into(),
                provider: provider.into(),
                scopes: vec![scope.into()],
            })
            .await
            .unwrap_err();
        assert_eq!(
            error.code,
            ErrorCode::PermissionDenied,
            "{plugin} {provider} {scope}"
        );
    }
}

#[tokio::test]
async fn callback_exchanges_the_verifier_once_and_seals_tokens() {
    let rig = rig();
    let (_, url) = rig.start().await;
    let state = query(&url, "state");
    assert!(
        rig.oauth
            .complete(Some("forged"), Some("good-code"), None)
            .await
            .is_err()
    );
    rig.oauth
        .complete(Some(&state), Some("good-code"), None)
        .await
        .unwrap();
    let (_, body) = rig.fake.sent("https://oauth2.example/token").remove(0);
    let form = Fake::form(&body);
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(form["code_verifier"].as_bytes()));
    assert_eq!(challenge, query(&url, "code_challenge"));
    assert_eq!(
        form["redirect_uri"],
        "https://lapis.example/plugin-oauth/callback"
    );
    // The state is single-use.
    assert!(
        rig.oauth
            .complete(Some(&state), Some("good-code"), None)
            .await
            .is_err()
    );

    let rows = rig.store.records();
    assert_eq!(rows.len(), 1);
    let sealed = String::from_utf8_lossy(&rows[0].sealed);
    assert!(!sealed.contains("access-1") && !sealed.contains("refresh-1"));
    let listed = match rig
        .call(C::List {
            plugin: "contacts".into(),
        })
        .await
        .unwrap()
    {
        R::Connections { connections } => connections,
        other => panic!("{other:?}"),
    };
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].scopes, vec![READ.to_owned()]);
    assert_eq!(listed[0].account.email.as_deref(), Some("a@example.com"));
    let text = serde_json::to_string(&listed).unwrap();
    assert!(!text.contains("access-") && !text.contains("refresh-"));

    // Another vault or plugin scope cannot see or open the connection.
    let foreign = rig
        .oauth
        .call(
            Uuid::new_v4(),
            rig.client,
            C::List {
                plugin: "contacts".into(),
            },
        )
        .await
        .unwrap();
    assert!(matches!(foreign, R::Connections { connections } if connections.is_empty()));
    let mut swapped = rows[0].clone();
    swapped.vault = Uuid::new_v4();
    rig.store.save(&swapped).await.unwrap_err();
}

#[tokio::test]
async fn denied_and_expired_consent_fail_the_attempt() {
    let rig = rig();
    let (attempt, url) = rig.start().await;
    let error = rig
        .oauth
        .complete(Some(&query(&url, "state")), None, Some("access_denied"))
        .await
        .unwrap_err();
    assert_eq!(error.message, "OAuth consent failed: access_denied");
    assert!(matches!(
        rig.call(C::Attempt {
            plugin: "contacts".into(),
            attempt
        })
        .await
        .unwrap(),
        R::Attempt {
            status: AttemptState::Failed,
            ..
        }
    ));
    // Another client of the same vault cannot read the attempt.
    let other = rig
        .oauth
        .call(
            rig.vault,
            Uuid::new_v4(),
            C::Attempt {
                plugin: "contacts".into(),
                attempt,
            },
        )
        .await
        .unwrap_err();
    assert_eq!(other.code, ErrorCode::NotFound);

    let (_, url) = rig.start().await;
    rig.clock.fetch_add(11 * 60_000, Ordering::SeqCst);
    assert!(
        rig.oauth
            .complete(Some(&query(&url, "state")), Some("good-code"), None)
            .await
            .is_err()
    );
    assert!(rig.fake.sent("https://oauth2.example/token").is_empty());
}

#[tokio::test]
async fn fetch_is_fenced_to_admitted_origins_and_host_headers() {
    let rig = rig();
    let id = rig.connect().await;
    for url in [
        "https://evil.example/v1/people",
        "http://people.googleapis.com/v1/people",
        "https://user:pw@people.googleapis.com/v1/people",
    ] {
        assert!(rig.fetch(id, url).await.is_err(), "{url}");
    }
    let header = rig
        .call(C::Fetch {
            plugin: "contacts".into(),
            connection: id,
            url: PEOPLE.into(),
            method: None,
            headers: BTreeMap::from([("Authorization".into(), "Bearer mine".into())]),
            body: None,
        })
        .await
        .unwrap_err();
    assert_eq!(header.code, ErrorCode::InvalidRequest);
    assert!(rig.fake.sent("https://evil.example").is_empty());

    match rig.fetch(id, PEOPLE).await.unwrap() {
        R::Response {
            status,
            headers,
            body,
        } => {
            assert_eq!(status, 200);
            assert_eq!(body, r#"{"connections":[]}"#);
            assert_eq!(headers["content-type"], "application/json");
            assert!(!headers.contains_key("set-cookie"));
        }
        other => panic!("{other:?}"),
    }
    let (headers, _) = rig.fake.sent(PEOPLE).remove(0);
    assert_eq!(headers["authorization"], "Bearer access-1");
}

#[tokio::test]
async fn expired_or_rejected_access_tokens_are_refreshed() {
    let rig = rig();
    let id = rig.connect().await;
    rig.clock.fetch_add(3600 * 1000, Ordering::SeqCst);
    assert!(matches!(
        rig.fetch(id, PEOPLE).await.unwrap(),
        R::Response { status: 200, .. }
    ));
    assert_eq!(rig.fake.sent("https://oauth2.example/token").len(), 2);
    assert_eq!(
        rig.fake.sent(PEOPLE).last().unwrap().0["authorization"],
        "Bearer access-2"
    );

    // The provider revokes the current access token early: one refresh, one retry.
    rig.fake.valid.lock().unwrap().retain(|t| t != "access-2");
    assert!(matches!(
        rig.fetch(id, PEOPLE).await.unwrap(),
        R::Response { status: 200, .. }
    ));
    assert_eq!(rig.fake.sent("https://oauth2.example/token").len(), 3);
    assert_eq!(
        rig.fake.sent(PEOPLE).last().unwrap().0["authorization"],
        "Bearer access-3"
    );
}

#[tokio::test]
async fn disconnect_revokes_the_refresh_token_and_deletes_the_row() {
    let rig = rig();
    let id = rig.connect().await;
    // A foreign vault cannot disconnect it.
    assert!(
        rig.oauth
            .call(
                Uuid::new_v4(),
                rig.client,
                C::Disconnect {
                    plugin: "contacts".into(),
                    connection: id
                }
            )
            .await
            .is_err()
    );
    rig.call(C::Disconnect {
        plugin: "contacts".into(),
        connection: id,
    })
    .await
    .unwrap();
    let (_, body) = rig.fake.sent("https://oauth2.example/revoke").remove(0);
    assert_eq!(Fake::form(&body)["token"], "refresh-1");
    assert!(rig.store.records().is_empty());
    assert_eq!(
        rig.fetch(id, PEOPLE).await.unwrap_err().code,
        ErrorCode::NotFound
    );
}

#[tokio::test]
async fn availability_lists_admitted_plugins_and_scopes() {
    let rig = rig();
    let availability = rig.oauth.availability();
    assert_eq!(availability.plugins, vec!["contacts".to_owned()]);
    assert_eq!(availability.providers[0].id, "google");
    assert!(rig.oauth.allows("contacts") && !rig.oauth.allows("tasks"));
}
