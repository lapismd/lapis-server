//! Host-run OAuth for plugins (Notes LN-PLUG-150). Consent uses PKCE S256 and a
//! single-use state; tokens are sealed at rest and only attached to requests
//! for the provider's admitted origins. Plugins and renderers hold handles.

mod http;
mod provider;
mod seal;
mod store;
mod wire;

pub use http::{HttpRequest, HttpResponse, MAX_RESPONSE_BYTES, OAuthHttp, ReqwestHttp};
pub use provider::{Provider, parse_plugins};
pub use seal::{Sealer, derive_key};
pub use store::{ConnectionRecord, ConnectionStore, MemoryConnectionStore};
pub use wire::{
    AttemptState, Availability, ConnectionSummary, OAuthAccount, PluginOAuthCommand,
    PluginOAuthReply, ProviderSummary,
};

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use lapis_app_protocol::{ErrorCode, ServiceError};
use seal::Tokens;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashMap},
    sync::{Arc, Mutex},
};
use uuid::Uuid;
use zeroize::Zeroizing;

pub type Result<T> = std::result::Result<T, ServiceError>;

const CONSENT_MS: i64 = 10 * 60_000;
const MAX_PENDING: usize = 32;
const MAX_CONNECTIONS: usize = 16;
const MAX_REQUEST_BODY: usize = 1024 * 1024;
const REFRESH_MARGIN_MS: i64 = 60_000;
const METHODS: [&str; 5] = ["GET", "POST", "PUT", "PATCH", "DELETE"];
const HOST_HEADERS: [&str; 6] = [
    "authorization",
    "cookie",
    "proxy-authorization",
    "host",
    "content-length",
    "transfer-encoding",
];

/// The renderer attachment that started or uses a connection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Scope {
    pub vault: Uuid,
    pub client: Uuid,
    pub plugin: String,
}

struct Pending {
    scope: Scope,
    provider: String,
    scopes: Vec<String>,
    verifier: Zeroizing<String>,
    attempt: Uuid,
    expires_at: i64,
}

struct Attempt {
    scope: Scope,
    state: AttemptState,
    connection: Option<ConnectionSummary>,
    message: Option<String>,
    expires_at: i64,
}

type Clock = Arc<dyn Fn() -> i64 + Send + Sync>;

pub struct PluginOAuth {
    providers: HashMap<String, Provider>,
    redirect_uri: String,
    http: Arc<dyn OAuthHttp>,
    store: Arc<dyn ConnectionStore>,
    sealer: Sealer,
    pending: Mutex<HashMap<String, Pending>>,
    attempts: Mutex<HashMap<Uuid, Attempt>>,
    now: Clock,
}

pub(crate) fn upstream(message: &str) -> ServiceError {
    error(ErrorCode::Io, message)
}
fn error(code: ErrorCode, message: &str) -> ServiceError {
    ServiceError {
        code,
        message: message.into(),
    }
}
fn denied() -> ServiceError {
    error(
        ErrorCode::PermissionDenied,
        "The plugin is not admitted to this OAuth provider",
    )
}
fn invalid(message: &str) -> ServiceError {
    error(ErrorCode::InvalidRequest, message)
}
fn storage(_: std::io::Error) -> ServiceError {
    upstream("OAuth connection storage is unavailable")
}
fn random(bytes: usize) -> Result<String> {
    let mut value = Zeroizing::new(vec![0u8; bytes]);
    getrandom::fill(&mut value).map_err(|_| upstream("Randomness is unavailable"))?;
    Ok(URL_SAFE_NO_PAD.encode(&*value))
}
fn system_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}
fn form(pairs: &[(&str, &str)]) -> Vec<u8> {
    let mut serializer = url::form_urlencoded::Serializer::new(String::new());
    for (name, value) in pairs {
        serializer.append_pair(name, value);
    }
    serializer.finish().into_bytes()
}
fn origin(url: &url::Url) -> String {
    url.origin().ascii_serialization()
}
/// Provider error codes are short tokens; anything else is not echoed.
fn provider_code(value: &str) -> &str {
    if !value.is_empty()
        && value.len() <= 64
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        value
    } else {
        "error"
    }
}

impl PluginOAuth {
    pub fn new(
        providers: Vec<Provider>,
        redirect_uri: String,
        http: Arc<dyn OAuthHttp>,
        store: Arc<dyn ConnectionStore>,
        key: &[u8; 32],
    ) -> Self {
        Self {
            providers: providers.into_iter().map(|p| (p.id.clone(), p)).collect(),
            redirect_uri,
            http,
            store,
            sealer: Sealer::new(key),
            pending: Mutex::default(),
            attempts: Mutex::default(),
            now: Arc::new(system_now),
        }
    }

    /// Replace the clock, for expiry tests.
    pub fn with_clock(mut self, now: impl Fn() -> i64 + Send + Sync + 'static) -> Self {
        self.now = Arc::new(now);
        self
    }

    pub fn redirect_uri(&self) -> &str {
        &self.redirect_uri
    }

    pub fn allows(&self, plugin: &str) -> bool {
        self.providers.values().any(|p| p.admits(plugin))
    }

    pub fn availability(&self) -> Availability {
        let mut plugins: Vec<String> = self
            .providers
            .values()
            .flat_map(|p| p.plugins.iter().cloned())
            .collect();
        plugins.sort();
        plugins.dedup();
        let mut providers: Vec<_> = self
            .providers
            .values()
            .map(|p| ProviderSummary {
                id: p.id.clone(),
                scopes: p.scopes.clone(),
            })
            .collect();
        providers.sort_by(|a, b| a.id.cmp(&b.id));
        Availability { plugins, providers }
    }

    pub async fn call(
        &self,
        vault: Uuid,
        client: Uuid,
        command: PluginOAuthCommand,
    ) -> Result<PluginOAuthReply> {
        use PluginOAuthCommand as C;
        let scope = |plugin: String| -> Result<Scope> {
            if !provider::valid_id(&plugin) || !self.allows(&plugin) {
                return Err(denied());
            }
            Ok(Scope {
                vault,
                client,
                plugin,
            })
        };
        match command {
            C::Start {
                plugin,
                provider,
                scopes,
            } => self.start(&scope(plugin)?, &provider, scopes),
            C::Attempt { plugin, attempt } => self.attempt(&scope(plugin)?, attempt),
            C::List { plugin } => Ok(PluginOAuthReply::Connections {
                connections: self.list(&scope(plugin)?).await?,
            }),
            C::Fetch {
                plugin,
                connection,
                url,
                method,
                headers,
                body,
            } => {
                self.fetch(&scope(plugin)?, connection, url, method, headers, body)
                    .await
            }
            C::Disconnect { plugin, connection } => {
                self.disconnect(&scope(plugin)?, connection).await?;
                Ok(PluginOAuthReply::Done)
            }
        }
    }

    fn prune(&self, now: i64) {
        if let Ok(mut pending) = self.pending.lock() {
            pending.retain(|_, p| p.expires_at > now);
        }
        if let Ok(mut attempts) = self.attempts.lock() {
            attempts.retain(|_, a| a.expires_at > now);
        }
    }

    fn start(&self, scope: &Scope, id: &str, scopes: Vec<String>) -> Result<PluginOAuthReply> {
        let provider = self
            .providers
            .get(id)
            .filter(|p| p.admits(&scope.plugin))
            .ok_or_else(denied)?;
        let mut requested: Vec<String> = Vec::new();
        for scope in scopes {
            if !provider.scopes.contains(&scope) {
                return Err(error(
                    ErrorCode::PermissionDenied,
                    "The host does not admit these OAuth scopes",
                ));
            }
            if !requested.contains(&scope) {
                requested.push(scope);
            }
        }
        if requested.is_empty() || requested.len() > 32 {
            return Err(invalid("Invalid OAuth scopes"));
        }
        let now = (self.now)();
        self.prune(now);
        let verifier = Zeroizing::new(random(48)?);
        let state = random(32)?;
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
        let attempt = Uuid::new_v4();
        let mut url = url::Url::parse(&provider.authorize_url)
            .map_err(|_| upstream("Invalid OAuth provider configuration"))?;
        let consent: Vec<&str> = provider
            .identity_scopes
            .iter()
            .chain(requested.iter())
            .map(String::as_str)
            .collect();
        {
            let mut query = url.query_pairs_mut();
            for (name, value) in &provider.authorize_params {
                query.append_pair(name, value);
            }
            query
                .append_pair("response_type", "code")
                .append_pair("client_id", &provider.client_id)
                .append_pair("redirect_uri", &self.redirect_uri)
                .append_pair("scope", &consent.join(" "))
                .append_pair("state", &state)
                .append_pair("code_challenge", &challenge)
                .append_pair("code_challenge_method", "S256");
        }
        let expires_at = now + CONSENT_MS;
        {
            let mut pending = self.pending.lock().map_err(|_| upstream("OAuth is busy"))?;
            if pending.len() >= MAX_PENDING {
                return Err(error(
                    ErrorCode::Busy,
                    "Too many OAuth consents are pending",
                ));
            }
            pending.insert(
                state,
                Pending {
                    scope: scope.clone(),
                    provider: provider.id.clone(),
                    scopes: requested,
                    verifier,
                    attempt,
                    expires_at,
                },
            );
        }
        self.attempts
            .lock()
            .map_err(|_| upstream("OAuth is busy"))?
            .insert(
                attempt,
                Attempt {
                    scope: scope.clone(),
                    state: AttemptState::Pending,
                    connection: None,
                    message: None,
                    expires_at,
                },
            );
        Ok(PluginOAuthReply::Started {
            attempt,
            url: url.into(),
        })
    }

    fn attempt(&self, scope: &Scope, attempt: Uuid) -> Result<PluginOAuthReply> {
        self.prune((self.now)());
        let attempts = self
            .attempts
            .lock()
            .map_err(|_| upstream("OAuth is busy"))?;
        let found = attempts
            .get(&attempt)
            .filter(|a| &a.scope == scope)
            .ok_or_else(|| error(ErrorCode::NotFound, "Unknown OAuth consent"))?;
        Ok(PluginOAuthReply::Attempt {
            status: found.state,
            connection: found.connection.clone(),
            message: found.message.clone(),
        })
    }

    fn finish(&self, attempt: Uuid, outcome: &Result<ConnectionSummary>) {
        if let Ok(mut attempts) = self.attempts.lock()
            && let Some(found) = attempts.get_mut(&attempt)
        {
            match outcome {
                Ok(connection) => {
                    found.state = AttemptState::Connected;
                    found.connection = Some(connection.clone());
                }
                Err(error) => {
                    found.state = AttemptState::Failed;
                    found.message = Some(error.message.clone());
                }
            }
        }
    }

    /// The provider redirect. The state is single-use and expires with its consent.
    pub async fn complete(
        &self,
        state: Option<&str>,
        code: Option<&str>,
        provider_error: Option<&str>,
    ) -> Result<ConnectionSummary> {
        let now = (self.now)();
        self.prune(now);
        let pending = state
            .and_then(|state| self.pending.lock().ok()?.remove(state))
            .filter(|p| p.expires_at > now)
            .ok_or_else(|| invalid("Unknown or expired OAuth consent"))?;
        let attempt = pending.attempt;
        let outcome = self.exchange(pending, code, provider_error, now).await;
        self.finish(attempt, &outcome);
        outcome
    }

    async fn exchange(
        &self,
        pending: Pending,
        code: Option<&str>,
        provider_error: Option<&str>,
        now: i64,
    ) -> Result<ConnectionSummary> {
        if let Some(code) = provider_error {
            return Err(error(
                ErrorCode::PermissionDenied,
                &format!("OAuth consent failed: {}", provider_code(code)),
            ));
        }
        let code = code
            .filter(|code| !code.is_empty() && code.len() <= 4096)
            .ok_or_else(|| invalid("OAuth consent returned no code"))?;
        let provider = self.providers.get(&pending.provider).ok_or_else(denied)?;
        if !provider.admits(&pending.scope.plugin) {
            return Err(denied());
        }
        let granted = self
            .token(
                provider,
                &[
                    ("grant_type", "authorization_code"),
                    ("code", code),
                    ("code_verifier", &pending.verifier),
                    ("redirect_uri", &self.redirect_uri),
                ],
                now,
            )
            .await?;
        let account = self.identify(provider, &granted.0.access_token).await?;
        let scope = &pending.scope;
        let existing = self
            .store
            .list(scope.vault, &scope.plugin)
            .await
            .map_err(storage)?;
        let replaced = existing
            .iter()
            .find(|row| row.provider == provider.id && row.account_id == account.id);
        if replaced.is_none() && existing.len() >= MAX_CONNECTIONS {
            return Err(error(ErrorCode::Busy, "Too many linked OAuth accounts"));
        }
        let id = replaced.map_or_else(Uuid::new_v4, |row| row.id);
        let mut tokens = granted.0;
        if tokens.refresh_token.is_none()
            && let Some(row) = replaced
            && let Some(previous) = self
                .sealer
                .open(scope.vault, &scope.plugin, id, &row.sealed)
        {
            tokens.refresh_token = previous.refresh_token.clone();
        }
        let record = ConnectionRecord {
            id,
            vault: scope.vault,
            plugin: scope.plugin.clone(),
            provider: provider.id.clone(),
            account_id: account.id,
            account_email: account.email,
            scopes: pending.scopes,
            expires_at: granted.1,
            sealed: self
                .sealer
                .seal(scope.vault, &scope.plugin, id, &tokens)
                .ok_or_else(|| upstream("OAuth tokens could not be sealed"))?,
            created_at: replaced.map_or(now, |row| row.created_at),
        };
        self.store.save(&record).await.map_err(storage)?;
        Ok(summary(&record))
    }

    async fn token(
        &self,
        provider: &Provider,
        params: &[(&str, &str)],
        now: i64,
    ) -> Result<(Tokens, Option<i64>)> {
        let mut pairs = vec![
            ("client_id", provider.client_id.as_str()),
            ("client_secret", provider.client_secret.as_str()),
        ];
        pairs.extend_from_slice(params);
        let response = self
            .http
            .send(HttpRequest {
                method: "POST".into(),
                url: provider.token_url.clone(),
                headers: vec![
                    (
                        "content-type".into(),
                        "application/x-www-form-urlencoded".into(),
                    ),
                    ("accept".into(), "application/json".into()),
                ],
                body: Some(form(&pairs)),
            })
            .await?;
        #[derive(serde::Deserialize)]
        struct Body {
            access_token: Option<String>,
            refresh_token: Option<String>,
            expires_in: Option<i64>,
            error: Option<String>,
        }
        let body: Body = serde_json::from_slice(&response.body)
            .map_err(|_| upstream("The OAuth token response is invalid"))?;
        let Some(access_token) = body.access_token.filter(|_| response.status < 300) else {
            if body.error.as_deref() == Some("invalid_grant") {
                return Err(error(
                    ErrorCode::PermissionDenied,
                    "The OAuth session expired; link the account again",
                ));
            }
            return Err(upstream(&match body.error {
                Some(code) => format!("OAuth token request failed: {}", provider_code(&code)),
                None => "OAuth token request failed".into(),
            }));
        };
        let expires_at = body
            .expires_in
            .filter(|seconds| (0..=31_536_000).contains(seconds))
            .map(|seconds| now + seconds * 1000);
        Ok((
            Tokens {
                access_token,
                refresh_token: body.refresh_token,
            },
            expires_at,
        ))
    }

    async fn identify(&self, provider: &Provider, access: &str) -> Result<OAuthAccount> {
        let response = self
            .http
            .send(HttpRequest {
                method: "GET".into(),
                url: provider.userinfo_url.clone(),
                headers: vec![("authorization".into(), format!("Bearer {access}"))],
                body: None,
            })
            .await?;
        #[derive(serde::Deserialize)]
        struct Body {
            sub: Option<String>,
            email: Option<String>,
        }
        let body: Option<Body> = serde_json::from_slice(&response.body).ok();
        match body {
            Some(Body {
                sub: Some(sub),
                email,
            }) if response.status < 300 && !sub.is_empty() && sub.len() <= 256 => {
                Ok(OAuthAccount {
                    id: sub,
                    email: email.filter(|e| e.len() <= 320),
                })
            }
            _ => Err(upstream("The OAuth account could not be identified")),
        }
    }

    async fn list(&self, scope: &Scope) -> Result<Vec<ConnectionSummary>> {
        Ok(self
            .store
            .list(scope.vault, &scope.plugin)
            .await
            .map_err(storage)?
            .iter()
            .map(summary)
            .collect())
    }

    async fn record(&self, scope: &Scope, id: Uuid) -> Result<(ConnectionRecord, Tokens)> {
        let record = self
            .store
            .list(scope.vault, &scope.plugin)
            .await
            .map_err(storage)?
            .into_iter()
            .find(|row| row.id == id)
            .ok_or_else(|| error(ErrorCode::NotFound, "Unknown OAuth connection"))?;
        let tokens = self
            .sealer
            .open(scope.vault, &scope.plugin, id, &record.sealed)
            .ok_or_else(|| upstream("OAuth tokens are unavailable"))?;
        Ok((record, tokens))
    }

    async fn refresh(
        &self,
        provider: &Provider,
        record: &mut ConnectionRecord,
        tokens: &mut Tokens,
    ) -> Result<()> {
        let refresh = tokens
            .refresh_token
            .clone()
            .map(Zeroizing::new)
            .ok_or_else(|| {
                error(
                    ErrorCode::PermissionDenied,
                    "The OAuth session expired; link the account again",
                )
            })?;
        let now = (self.now)();
        let (mut next, expires_at) = self
            .token(
                provider,
                &[("grant_type", "refresh_token"), ("refresh_token", &refresh)],
                now,
            )
            .await?;
        if next.refresh_token.is_none() {
            next.refresh_token = Some(refresh.to_string());
        }
        let sealed = self
            .sealer
            .seal(record.vault, &record.plugin, record.id, &next)
            .ok_or_else(|| upstream("OAuth tokens could not be sealed"))?;
        self.store
            .update_tokens(record.vault, &record.plugin, record.id, &sealed, expires_at)
            .await
            .map_err(storage)?;
        record.sealed = sealed;
        record.expires_at = expires_at;
        *tokens = next;
        Ok(())
    }

    async fn fetch(
        &self,
        scope: &Scope,
        id: Uuid,
        url: String,
        method: Option<String>,
        headers: BTreeMap<String, String>,
        body: Option<String>,
    ) -> Result<PluginOAuthReply> {
        let method = method.unwrap_or_else(|| "GET".into());
        if !METHODS.contains(&method.as_str()) {
            return Err(invalid("Invalid OAuth request method"));
        }
        let target = url::Url::parse(&url).map_err(|_| invalid("Invalid OAuth request URL"))?;
        if target.scheme() != "https"
            || !target.username().is_empty()
            || target.password().is_some()
        {
            return Err(invalid("OAuth requests must use https without credentials"));
        }
        if body.as_ref().is_some_and(|b| b.len() > MAX_REQUEST_BODY) {
            return Err(invalid("OAuth request body exceeds the limit"));
        }
        let mut forwarded = Vec::new();
        for (name, value) in headers {
            let lower = name.to_ascii_lowercase();
            if HOST_HEADERS.contains(&lower.as_str()) {
                return Err(invalid(&format!("The host owns the {lower} header")));
            }
            if reqwest::header::HeaderName::from_bytes(lower.as_bytes()).is_err()
                || reqwest::header::HeaderValue::from_str(&value).is_err()
            {
                return Err(invalid("Invalid OAuth request header"));
            }
            forwarded.push((lower, value));
        }
        let (mut record, mut tokens) = self.record(scope, id).await?;
        let provider = self
            .providers
            .get(&record.provider)
            .filter(|p| p.admits(&scope.plugin))
            .ok_or_else(denied)?;
        let allowed = origin(&target);
        if !provider.origins.iter().any(|o| o == &allowed) {
            return Err(error(
                ErrorCode::PermissionDenied,
                &format!("The OAuth provider does not allow {allowed}"),
            ));
        }
        if record
            .expires_at
            .is_some_and(|at| at - REFRESH_MARGIN_MS <= (self.now)())
        {
            self.refresh(provider, &mut record, &mut tokens).await?;
        }
        let send = |tokens: &Tokens| {
            let mut headers = forwarded.clone();
            headers.push((
                "authorization".into(),
                format!("Bearer {}", tokens.access_token),
            ));
            self.http.send(HttpRequest {
                method: method.clone(),
                url: target.to_string(),
                headers,
                body: body.clone().map(String::into_bytes),
            })
        };
        let mut response = send(&tokens).await?;
        if response.status == 401 && tokens.refresh_token.is_some() {
            self.refresh(provider, &mut record, &mut tokens).await?;
            response = send(&tokens).await?;
        }
        let mut headers = BTreeMap::<String, String>::new();
        for (name, value) in response.headers {
            let name = name.to_ascii_lowercase();
            if name == "set-cookie" || name == "set-cookie2" {
                continue;
            }
            headers
                .entry(name)
                .and_modify(|joined| {
                    joined.push_str(", ");
                    joined.push_str(&value);
                })
                .or_insert(value);
        }
        Ok(PluginOAuthReply::Response {
            status: response.status,
            headers,
            body: String::from_utf8_lossy(&response.body).into_owned(),
        })
    }

    async fn disconnect(&self, scope: &Scope, id: Uuid) -> Result<()> {
        let (record, tokens) = self.record(scope, id).await?;
        if let Some(provider) = self.providers.get(&record.provider)
            && let Some(revoke) = &provider.revoke_url
        {
            let token = tokens
                .refresh_token
                .as_deref()
                .unwrap_or(&tokens.access_token);
            // Revocation is best effort: the local tokens are deleted either way.
            let _ = self
                .http
                .send(HttpRequest {
                    method: "POST".into(),
                    url: revoke.clone(),
                    headers: vec![(
                        "content-type".into(),
                        "application/x-www-form-urlencoded".into(),
                    )],
                    body: Some(form(&[("token", token)])),
                })
                .await;
        }
        self.store
            .delete(scope.vault, &scope.plugin, id)
            .await
            .map_err(storage)
    }
}

fn summary(record: &ConnectionRecord) -> ConnectionSummary {
    ConnectionSummary {
        id: record.id,
        provider: record.provider.clone(),
        account: OAuthAccount {
            id: record.account_id.clone(),
            email: record.account_email.clone(),
        },
        scopes: record.scopes.clone(),
        expires_at: record.expires_at,
    }
}
