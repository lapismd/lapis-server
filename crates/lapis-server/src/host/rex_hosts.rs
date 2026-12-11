//! Owner-added Rex hosts reached over SSH (SRV-HST-030).
//!
//! Host records and keys live only in credential custody, under the reserved
//! `RexHosts` namespace. Each trusted host gets its own Rex mirror, whose
//! connector opens an in-process SSH bridge and reaches it as a forwarded Rex.
use super::{
    Host, Principal, Result, error,
    rex::{Connector, Rex},
    rex_ssh::{self, Bridge, Target},
};
use crate::credentials::{CredentialNamespace, CredentialStore};
use lapis_app_core::credentials::{
    CredentialError, ScopedCredentialStore, SecretBytes, SecretName,
};
use lapis_app_protocol::{
    ErrorCode, ServiceError,
    terminal::{
        RexHostCommand, RexHostKey, RexHostProblem, RexHostStatus, RexHostSummary, RexHostValue,
    },
};
use lapis_terminal_rex::RexProvider;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    io,
    sync::{Arc, Mutex, MutexGuard},
};
use uuid::Uuid;

/// Most hosts one owner may add.
pub const MAX_HOSTS: usize = 16;
const INDEX: &str = "hosts";
const MAX_LABEL: usize = 64;
const MAX_HOSTNAME: usize = 253;
const MAX_USERNAME: usize = 64;
const MAX_SOCKET: usize = 512;
const MAX_IMPORTED_KEY: usize = 16 * 1024;

/// A host record as custody stores it, without its key.
#[derive(Clone, Serialize, Deserialize)]
struct Stored {
    id: Uuid,
    label: String,
    hostname: String,
    port: u16,
    username: String,
    remote_socket: Option<String>,
    public_key: String,
    fingerprint: Option<String>,
}

/// One host's mirror and the bridge its connector opened.
struct Mirror {
    rex: Arc<Rex>,
    bridge: Arc<Mutex<Option<Bridge>>>,
    problem: Arc<Mutex<Option<RexHostProblem>>>,
}

impl Mirror {
    fn close(&self) {
        self.rex.shutdown();
        lock(&self.bridge).take();
    }
}

/// The server's own Rex plus the hosts the owner added.
pub(crate) struct RexHosts {
    server: Arc<Rex>,
    mirrors: Mutex<HashMap<Uuid, Mirror>>,
    /// The fingerprint each host last presented to `probe`.
    probes: Mutex<HashMap<Uuid, String>>,
    /// Serializes index read-modify-write.
    writes: Mutex<()>,
    /// SSH sessions and bridges run here, apart from request threads.
    runtime: Mutex<Option<tokio::runtime::Runtime>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

fn invalid(message: &str) -> ServiceError {
    error(ErrorCode::InvalidRequest, message)
}

fn not_found() -> ServiceError {
    error(ErrorCode::NotFound, "Rex host not found")
}

fn custody(error_: CredentialError) -> ServiceError {
    match error_ {
        CredentialError::InvalidInput => invalid("Invalid Rex host"),
        CredentialError::Locked | CredentialError::Unavailable => error(
            ErrorCode::Unsupported,
            "Rex hosts need unlocked credential storage",
        ),
    }
}

fn message(problem: RexHostProblem) -> &'static str {
    match problem {
        RexHostProblem::CredentialsLocked => "Rex hosts need unlocked credential storage",
        RexHostProblem::HostKeyUnknown => "Trust the host key before connecting",
        RexHostProblem::HostKeyChanged => "The host key changed",
        RexHostProblem::AuthFailed => "The host refused the key",
        RexHostProblem::Unreachable => "The host is unreachable",
        RexHostProblem::RexUnavailable => "Rex is unavailable on the host",
    }
}

fn name(value: &str) -> Result<SecretName> {
    SecretName::new(value).map_err(custody)
}

fn text(value: String, limit: usize, what: &str) -> Result<String> {
    let value = value.trim().to_owned();
    if value.is_empty() || value.len() > limit || value.chars().any(char::is_control) {
        return Err(invalid(&format!("Invalid {what}")));
    }
    Ok(value)
}

/// A host name or address. It may not look like an option or carry spaces.
fn hostname(value: String) -> Result<String> {
    let value = text(value, MAX_HOSTNAME, "hostname")?;
    if value.starts_with('-') || value.contains(char::is_whitespace) || value.contains('/') {
        return Err(invalid("Invalid hostname"));
    }
    Ok(value)
}

fn username(value: String) -> Result<String> {
    let value = text(value, MAX_USERNAME, "username")?;
    if value.starts_with('-') || value.contains(char::is_whitespace) || value.contains('@') {
        return Err(invalid("Invalid username"));
    }
    Ok(value)
}

fn remote_socket(value: Option<String>) -> Result<Option<String>> {
    match value.map(|value| value.trim().to_owned()) {
        None => Ok(None),
        Some(value) if value.is_empty() => Ok(None),
        Some(value)
            if value.starts_with('/')
                && value.len() <= MAX_SOCKET
                && !value.chars().any(char::is_control) =>
        {
            Ok(Some(value))
        }
        Some(_) => Err(invalid("The remote socket must be an absolute path")),
    }
}

fn port(value: Option<u16>) -> Result<u16> {
    match value.unwrap_or(22) {
        0 => Err(invalid("Invalid port")),
        port => Ok(port),
    }
}

/// The owner's `RexHosts` custody scope.
pub(crate) type Custody = Option<(Arc<CredentialStore>, Uuid)>;

fn scope(custody_: &Custody) -> Result<Arc<dyn ScopedCredentialStore>> {
    let (store, owner) = custody_.as_ref().ok_or_else(|| {
        error(
            ErrorCode::Unsupported,
            "Rex hosts need unlocked credential storage",
        )
    })?;
    store
        .scope(*owner, CredentialNamespace::RexHosts)
        .map_err(custody)
}

fn load(scope: &dyn ScopedCredentialStore) -> Result<Vec<Stored>> {
    match scope.get(&name(INDEX)?).map_err(custody)? {
        None => Ok(Vec::new()),
        Some(bytes) => serde_json::from_slice(bytes.expose_secret())
            .map_err(|_| error(ErrorCode::Io, "Rex hosts could not be read")),
    }
}

fn save(scope: &dyn ScopedCredentialStore, hosts: &[Stored]) -> Result<()> {
    let bytes = serde_json::to_vec(hosts)
        .map_err(|_| error(ErrorCode::Io, "Rex hosts could not be saved"))?;
    scope
        .set(&name(INDEX)?, &SecretBytes::new(bytes).map_err(custody)?)
        .map_err(custody)
}

fn key_name(id: Uuid) -> Result<SecretName> {
    name(&format!("key:{id}"))
}

fn load_key(scope: &dyn ScopedCredentialStore, id: Uuid) -> Result<russh::keys::PrivateKey> {
    let bytes = scope
        .get(&key_name(id)?)
        .map_err(custody)?
        .ok_or_else(not_found)?;
    let text = std::str::from_utf8(bytes.expose_secret())
        .map_err(|_| error(ErrorCode::Io, "Rex host key could not be read"))?;
    rex_ssh::import_key(text).ok_or_else(|| error(ErrorCode::Io, "Rex host key could not be read"))
}

impl RexHosts {
    pub fn new(server: Rex) -> Self {
        Self {
            server: Arc::new(server),
            mirrors: Mutex::default(),
            probes: Mutex::default(),
            writes: Mutex::default(),
            runtime: Mutex::default(),
        }
    }

    fn runtime(&self) -> Result<tokio::runtime::Handle> {
        let mut runtime = lock(&self.runtime);
        if runtime.is_none() {
            *runtime = Some(
                tokio::runtime::Builder::new_multi_thread()
                    .worker_threads(1)
                    .thread_name("lapis-rex-ssh")
                    .enable_all()
                    .build()
                    .map_err(|_| error(ErrorCode::Io, "Rex hosts are unavailable"))?,
            );
        }
        Ok(runtime.as_ref().map(|r| r.handle().clone()).expect("set"))
    }

    /// The Rex a mux request addresses: the server's own, or a trusted host's.
    pub fn mirror(&self, host: Option<Uuid>, custody_: &Custody) -> Result<Arc<Rex>> {
        let Some(id) = host else {
            return Ok(self.server.clone());
        };
        if let Some(mirror) = lock(&self.mirrors).get(&id) {
            return Ok(mirror.rex.clone());
        }
        let scope = scope(custody_)?;
        let stored = load(&*scope)?
            .into_iter()
            .find(|host| host.id == id)
            .ok_or_else(not_found)?;
        let fingerprint = stored.fingerprint.clone().ok_or_else(|| {
            error(
                ErrorCode::PermissionDenied,
                message(RexHostProblem::HostKeyUnknown),
            )
        })?;
        let target = Target {
            hostname: stored.hostname,
            port: stored.port,
            username: stored.username,
            key: Arc::new(load_key(&*scope, id)?),
            fingerprint,
            remote_socket: stored.remote_socket,
        };
        let runtime = self.runtime()?;
        let bridge: Arc<Mutex<Option<Bridge>>> = Arc::default();
        let problem: Arc<Mutex<Option<RexHostProblem>>> = Arc::default();
        let connector: Connector = {
            let (bridge, problem) = (bridge.clone(), problem.clone());
            Arc::new(move || {
                let mut slot = lock(&bridge);
                if !slot.as_ref().is_some_and(Bridge::alive) {
                    *slot = None;
                    let opened = Bridge::open(&runtime, target.clone()).inspect_err(|found| {
                        *lock(&problem) = Some(*found);
                    });
                    *slot = Some(opened.map_err(|_| io::Error::other("Rex host unreachable"))?);
                }
                let path = slot.as_ref().map(|b| b.path().to_owned()).expect("set");
                drop(slot);
                let provider = RexProvider::connect_forwarded(&path);
                *lock(&problem) = provider.is_err().then_some(RexHostProblem::RexUnavailable);
                provider
            })
        };
        let mut mirrors = lock(&self.mirrors);
        let mirror = mirrors.entry(id).or_insert_with(|| Mirror {
            rex: Arc::new(Rex::with_forwarded_connector(connector)),
            bridge,
            problem,
        });
        Ok(mirror.rex.clone())
    }

    fn status(&self, id: Uuid, trusted: bool) -> RexHostStatus {
        let mirrors = lock(&self.mirrors);
        let mirror = mirrors.get(&id);
        let rex_host_id = mirror.and_then(|mirror| mirror.rex.host_id());
        RexHostStatus {
            connected: rex_host_id.is_some(),
            problem: if trusted {
                mirror.and_then(|mirror| *lock(&mirror.problem))
            } else {
                Some(RexHostProblem::HostKeyUnknown)
            },
            rex_host_id,
        }
    }

    fn summary(&self, stored: Stored) -> RexHostSummary {
        let status = self.status(stored.id, stored.fingerprint.is_some());
        RexHostSummary {
            host_id: stored.id,
            label: stored.label,
            hostname: stored.hostname,
            port: stored.port,
            username: stored.username,
            remote_socket: stored.remote_socket,
            public_key: stored.public_key,
            fingerprint: stored.fingerprint,
            status,
        }
    }

    /// Drops a host's mirror and bridge; its clients read their sessions as gone.
    fn close(&self, id: Uuid) {
        if let Some(mirror) = lock(&self.mirrors).remove(&id) {
            mirror.close();
        }
    }

    pub fn command(&self, custody_: &Custody, command: RexHostCommand) -> Result<RexHostValue> {
        use RexHostCommand as C;
        let scope = scope(custody_)?;
        let find = |hosts: &[Stored], id: Uuid| -> Result<usize> {
            hosts
                .iter()
                .position(|host| host.id == id)
                .ok_or_else(not_found)
        };
        Ok(match command {
            C::List {} => RexHostValue::Hosts {
                hosts: load(&*scope)?
                    .into_iter()
                    .map(|stored| self.summary(stored))
                    .collect(),
            },
            C::Add {
                label,
                hostname: host,
                port: at,
                username: user,
                remote_socket: socket,
                key,
            } => {
                let label = text(label, MAX_LABEL, "label")?;
                let host = hostname(host)?;
                let user = username(user)?;
                let socket = remote_socket(socket)?;
                let port = port(at)?;
                let key = match key {
                    RexHostKey::Generate {} => rex_ssh::generate_key()
                        .map_err(|_| error(ErrorCode::Io, "Key generation failed"))?,
                    RexHostKey::Import { private_key } => {
                        let private_key = zeroize::Zeroizing::new(private_key);
                        if private_key.len() > MAX_IMPORTED_KEY {
                            return Err(invalid("Invalid private key"));
                        }
                        rex_ssh::import_key(&private_key).ok_or_else(|| {
                            invalid("Give an unencrypted OpenSSH or PEM private key")
                        })?
                    }
                };
                let _guard = lock(&self.writes);
                let mut hosts = load(&*scope)?;
                if hosts.len() >= MAX_HOSTS {
                    return Err(error(ErrorCode::Busy, "Too many Rex hosts"));
                }
                let stored = Stored {
                    id: Uuid::new_v4(),
                    label,
                    hostname: host,
                    port,
                    username: user,
                    remote_socket: socket,
                    public_key: rex_ssh::public_key(&key),
                    fingerprint: None,
                };
                let encoded = rex_ssh::encode_key(&key)
                    .map_err(|_| error(ErrorCode::Io, "Key could not be stored"))?;
                scope
                    .set(
                        &key_name(stored.id)?,
                        &SecretBytes::new(encoded.as_bytes().to_vec()).map_err(custody)?,
                    )
                    .map_err(custody)?;
                hosts.push(stored.clone());
                save(&*scope, &hosts)?;
                RexHostValue::Host {
                    host: self.summary(stored),
                }
            }
            C::Update {
                host_id,
                label,
                hostname: host,
                port: at,
                username: user,
                remote_socket: socket,
            } => {
                let _guard = lock(&self.writes);
                let mut hosts = load(&*scope)?;
                let index = find(&hosts, host_id)?;
                let mut next = hosts[index].clone();
                if let Some(label) = label {
                    next.label = text(label, MAX_LABEL, "label")?;
                }
                if let Some(host) = host {
                    next.hostname = hostname(host)?;
                }
                if at.is_some() {
                    next.port = port(at)?;
                }
                if let Some(user) = user {
                    next.username = username(user)?;
                }
                if socket.is_some() {
                    next.remote_socket = remote_socket(socket)?;
                }
                let current = &hosts[index];
                let moved = (&next.hostname, next.port) != (&current.hostname, current.port);
                if moved {
                    next.fingerprint = None;
                }
                let retarget = moved
                    || next.username != current.username
                    || next.remote_socket != current.remote_socket;
                hosts[index] = next.clone();
                save(&*scope, &hosts)?;
                if retarget {
                    self.close(host_id);
                    lock(&self.probes).remove(&host_id);
                }
                RexHostValue::Host {
                    host: self.summary(next),
                }
            }
            C::Probe { host_id } => {
                let hosts = load(&*scope)?;
                let stored = &hosts[find(&hosts, host_id)?];
                match rex_ssh::probe_blocking(
                    &self.runtime()?,
                    stored.hostname.clone(),
                    stored.port,
                ) {
                    Ok(fingerprint) => {
                        lock(&self.probes).insert(host_id, fingerprint.clone());
                        RexHostValue::Probe {
                            fingerprint: Some(fingerprint),
                            problem: None,
                        }
                    }
                    Err(problem) => RexHostValue::Probe {
                        fingerprint: None,
                        problem: Some(problem),
                    },
                }
            }
            C::Trust {
                host_id,
                fingerprint,
            } => {
                if lock(&self.probes).get(&host_id) != Some(&fingerprint) {
                    return Err(invalid("Probe the host and trust the key it presents"));
                }
                let _guard = lock(&self.writes);
                let mut hosts = load(&*scope)?;
                let index = find(&hosts, host_id)?;
                hosts[index].fingerprint = Some(fingerprint);
                save(&*scope, &hosts)?;
                // A new pin applies to the next connection.
                self.close(host_id);
                RexHostValue::Host {
                    host: self.summary(hosts[index].clone()),
                }
            }
            C::Connect { host_id } => {
                let hosts = load(&*scope)?;
                let stored = hosts[find(&hosts, host_id)?].clone();
                if stored.fingerprint.is_some() {
                    let rex = self.mirror(Some(host_id), custody_)?;
                    // The outcome is in the status; the error says no more.
                    let _ = rex.connect();
                }
                RexHostValue::Host {
                    host: self.summary(stored),
                }
            }
            C::Remove { host_id } => {
                let _guard = lock(&self.writes);
                let mut hosts = load(&*scope)?;
                let index = find(&hosts, host_id)?;
                hosts.remove(index);
                save(&*scope, &hosts)?;
                scope.delete(&key_name(host_id)?).map_err(custody)?;
                self.close(host_id);
                lock(&self.probes).remove(&host_id);
                RexHostValue::Done {}
            }
        })
    }

    /// Releases a retired client's sessions on every Rex.
    pub fn release(&self, client: Uuid) {
        self.server.release(client);
        let mirrors: Vec<Arc<Rex>> = lock(&self.mirrors)
            .values()
            .map(|mirror| mirror.rex.clone())
            .collect();
        for rex in mirrors {
            rex.release(client);
        }
    }

    pub fn shutdown(&self) {
        self.server.shutdown();
        for (_, mirror) in lock(&self.mirrors).drain() {
            mirror.close();
        }
        if let Some(runtime) = lock(&self.runtime).take() {
            runtime.shutdown_background();
        }
    }
}

impl Drop for RexHosts {
    fn drop(&mut self) {
        // A runtime dropped on an async thread would panic.
        if let Some(runtime) = lock(&self.runtime).take() {
            runtime.shutdown_background();
        }
    }
}

impl Host {
    fn rex_custody(&self) -> Custody {
        self.plugin_credentials
            .as_ref()
            .map(|credentials| (credentials.store.clone(), credentials.owner))
    }

    /// The Rex a mux request addresses (SRV-HST-029, SRV-HST-030).
    pub(super) fn rex_for(&self, host: Option<Uuid>) -> Result<Arc<Rex>> {
        self.rex.mirror(host, &self.rex_custody())
    }

    pub fn rex_hosts(
        &self,
        id: Uuid,
        principal: Principal,
        command: RexHostCommand,
    ) -> Result<RexHostValue> {
        self.client(id, principal)?;
        let value = self.rex.command(&self.rex_custody(), command)?;
        self.client(id, principal)?;
        Ok(value)
    }

    /// Lends credential custody to Rex hosts, as an installation does; tests
    /// use a disposable store.
    pub fn with_credential_custody(mut self, store: Arc<CredentialStore>, owner: Uuid) -> Self {
        self.plugin_credentials = Some(super::plugin_credentials::PluginCredentials {
            store,
            owner,
            grants: Default::default(),
        });
        self
    }
}
