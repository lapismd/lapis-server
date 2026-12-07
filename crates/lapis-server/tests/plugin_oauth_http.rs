#![cfg(unix)]
//! SRV-OAUTH-005: the HTTP surface with a fake provider. No request leaves the process.

use lapis_app_core::plugin_oauth::{
    HttpRequest, HttpResponse, MemoryConnectionStore, OAuthHttp, PluginOAuth, Provider, derive_key,
};
use lapis_app_protocol::{ClientDescriptor, PROTOCOL_MAJOR, ServiceError};
use lapis_server::{
    config::{Config, VaultConfig},
    host::Host,
    http::{Authentication, router},
};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use uuid::Uuid;
use zeroize::Zeroizing;

const TOKEN: &str = "plugin-oauth-qualification-owner-token-0123456789";
const READ: &str = "https://www.googleapis.com/auth/contacts.readonly";

#[derive(Default)]
struct Fake(Mutex<Vec<String>>);

#[async_trait::async_trait]
impl OAuthHttp for Fake {
    async fn send(&self, request: HttpRequest) -> Result<HttpResponse, ServiceError> {
        self.0.lock().unwrap().push(request.url.clone());
        let authorized = request
            .headers
            .iter()
            .any(|(n, v)| n == "authorization" && v == "Bearer access-token");
        let body = match request.url.as_str() {
            "https://oauth2.example/token" => {
                json!({"access_token":"access-token","refresh_token":"refresh-token","expires_in":3600})
            }
            "https://oauth2.example/userinfo" if authorized => json!({"sub":"account"}),
            url if url.starts_with("https://people.googleapis.com/") && authorized => {
                json!({"connections":[{"resourceName":"people/1"}]})
            }
            _ => json!({}),
        };
        Ok(HttpResponse {
            status: 200,
            headers: vec![("content-type".into(), "application/json".into())],
            body: serde_json::to_vec(&body).unwrap(),
        })
    }
}

struct Fixture {
    _vault: tempfile::TempDir,
    id: Uuid,
    base: String,
    client: reqwest::Client,
    fake: Arc<Fake>,
    server: tokio::task::JoinHandle<()>,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        self.server.abort();
    }
}

impl Fixture {
    async fn start(oauth: bool) -> Self {
        let vault = tempfile::tempdir().unwrap();
        let id = Uuid::new_v4();
        let config = Config {
            vaults: vec![VaultConfig {
                id,
                name: "Vault".into(),
                root: vault.path().into(),
            }],
        };
        let fake = Arc::new(Fake::default());
        let mut host = Host::new(config).unwrap();
        if oauth {
            let mut google = Provider::google(
                "client-id".into(),
                Zeroizing::new("client-secret".into()),
                vec!["contacts".into()],
            );
            google.token_url = "https://oauth2.example/token".into();
            google.userinfo_url = "https://oauth2.example/userinfo".into();
            google.revoke_url = Some("https://oauth2.example/revoke".into());
            host = host.with_plugin_oauth(Arc::new(PluginOAuth::new(
                vec![google],
                "http://localhost/plugin-oauth/callback".into(),
                fake.clone(),
                Arc::new(MemoryConnectionStore::default()),
                &derive_key(&[3; 32]),
            )));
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
            _vault: vault,
            id,
            base,
            client: reqwest::Client::new(),
            fake,
            server,
        }
    }

    fn owner(&self, request: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        request
            .bearer_auth(TOKEN)
            .header("x-lapis-protocol", PROTOCOL_MAJOR)
    }

    async fn attach(&self) -> (ClientDescriptor, bool) {
        let response = self
            .owner(
                self.client
                    .post(format!("{}/api/v3/vaults/{}/clients", self.base, self.id)),
            )
            .json(&json!({"protocol_version":PROTOCOL_MAJOR}))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap();
        let advertised = response.headers().get("x-lapis-plugin-oauth").is_some();
        (response.json().await.unwrap(), advertised)
    }

    async fn call(&self, client: Uuid, command: Value) -> (u16, Value) {
        let response = self
            .owner(self.client.post(format!(
                "{}/api/v3/clients/{client}/plugin-oauth",
                self.base
            )))
            .json(&command)
            .send()
            .await
            .unwrap();
        (
            response.status().as_u16(),
            response.json().await.unwrap_or(Value::Null),
        )
    }
}

#[tokio::test]
async fn an_installation_without_oauth_does_not_offer_it() {
    let fixture = Fixture::start(false).await;
    let (descriptor, advertised) = fixture.attach().await;
    assert!(!advertised);
    let (status, _) = fixture
        .call(
            descriptor.client_id,
            json!({"kind":"list","plugin":"contacts"}),
        )
        .await;
    assert_eq!(status, 501);
    let callback = fixture
        .client
        .get(format!(
            "{}/plugin-oauth/callback?state=x&code=y",
            fixture.base
        ))
        .send()
        .await
        .unwrap();
    assert_eq!(callback.status(), 400);
}

#[tokio::test]
async fn consent_callback_fetch_and_disconnect_never_return_tokens() {
    let fixture = Fixture::start(true).await;
    let (descriptor, advertised) = fixture.attach().await;
    assert!(advertised);
    let client = descriptor.client_id;

    let availability: Value = fixture
        .owner(fixture.client.get(format!(
            "{}/api/v3/clients/{client}/plugin-oauth",
            fixture.base
        )))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(availability["plugins"], json!(["contacts"]));

    // Unauthenticated callers cannot start consent.
    let anonymous = fixture
        .client
        .post(format!(
            "{}/api/v3/clients/{client}/plugin-oauth",
            fixture.base
        ))
        .json(&json!({"kind":"list","plugin":"contacts"}))
        .send()
        .await
        .unwrap();
    assert_eq!(anonymous.status(), 401);

    let (status, started) = fixture
        .call(
            client,
            json!({"kind":"start","plugin":"contacts","provider":"google","scopes":[READ]}),
        )
        .await;
    assert_eq!(status, 200, "{started}");
    let url = url::Url::parse(started["url"].as_str().unwrap()).unwrap();
    assert!(!url.as_str().contains("client-secret"));
    let state = url
        .query_pairs()
        .find(|(n, _)| n == "state")
        .unwrap()
        .1
        .into_owned();

    // The provider redirect is public and bound by the single-use state.
    let callback = fixture
        .client
        .get(format!("{}/plugin-oauth/callback", fixture.base))
        .query(&[("state", state.as_str()), ("code", "code")])
        .send()
        .await
        .unwrap();
    assert_eq!(callback.status(), 200);
    assert_eq!(callback.headers()["referrer-policy"], "no-referrer");
    assert!(
        callback.headers()["content-security-policy"]
            .to_str()
            .unwrap()
            .starts_with("default-src 'none'")
    );
    let page = callback.text().await.unwrap();
    assert!(!page.contains("access-token") && !page.contains("refresh-token"));

    let (_, attempt) = fixture
        .call(
            client,
            json!({"kind":"attempt","plugin":"contacts","attempt":started["attempt"]}),
        )
        .await;
    assert_eq!(attempt["status"], "connected");
    let connection = attempt["connection"]["id"].clone();

    let (status, response) = fixture
        .call(
            client,
            json!({"kind":"fetch","plugin":"contacts","connection":connection,
                   "url":"https://people.googleapis.com/v1/people/me/connections"}),
        )
        .await;
    assert_eq!(status, 200, "{response}");
    assert!(response["body"].as_str().unwrap().contains("people/1"));
    let (status, _) = fixture
        .call(
            client,
            json!({"kind":"fetch","plugin":"contacts","connection":connection,
                   "url":"https://oauth2.example/token"}),
        )
        .await;
    assert_eq!(status, 403);

    let (_, listed) = fixture
        .call(client, json!({"kind":"list","plugin":"contacts"}))
        .await;
    let text = listed.to_string();
    assert!(!text.contains("access-token") && !text.contains("refresh-token"));

    let (status, _) = fixture
        .call(
            client,
            json!({"kind":"disconnect","plugin":"contacts","connection":connection}),
        )
        .await;
    assert_eq!(status, 200);
    assert!(
        fixture
            .fake
            .0
            .lock()
            .unwrap()
            .iter()
            .any(|u| u == "https://oauth2.example/revoke")
    );
    let (_, listed) = fixture
        .call(client, json!({"kind":"list","plugin":"contacts"}))
        .await;
    assert_eq!(listed["connections"], json!([]));

    // A plugin outside the allow-list is refused.
    let (status, _) = fixture
        .call(client, json!({"kind":"list","plugin":"tasks"}))
        .await;
    assert_eq!(status, 403);
}
