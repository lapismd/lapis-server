//! An in-process `ssh -L` to a Rex socket on an owner-added host (SRV-HST-030).
//! Moved from `lapis-server` with no change of behaviour.
//!
//! The bridge listens on a mode-0600 Unix socket in a private 0700 directory
//! of the server's user. Each accepted connection is carried to the remote Rex
//! socket over an SSH `direct-streamlocal@openssh.com` channel. The SSH session
//! is reopened when it drops, and every reopening re-checks the pinned host
//! key. Keys stay in memory; nothing here runs `ssh` or writes a key file.
use lapis_app_protocol::terminal::RexHostProblem;
use russh::{
    ChannelMsg,
    client::{self, AuthResult, Handle},
    keys::{HashAlg, PrivateKey, PrivateKeyWithHashAlg, PublicKeyOrCertificate},
};
use std::{
    io,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::{net::UnixListener, runtime, sync::Mutex as AsyncMutex, task::JoinHandle};

const CONNECT_DEADLINE: Duration = Duration::from_secs(15);
const DISCOVER_DEADLINE: Duration = Duration::from_secs(20);
const MAX_DISCOVERY_OUTPUT: usize = 64 * 1024;
/// The command that reports, and if needed starts, the remote user's Rex.
const DISCOVER_COMMAND: &str = "rex server start --json";

/// Where and as whom to connect. The key never leaves the process.
#[derive(Clone)]
pub(super) struct Target {
    pub hostname: String,
    pub port: u16,
    pub username: String,
    pub key: Arc<PrivateKey>,
    /// The trusted `SHA256:` host-key fingerprint.
    pub fingerprint: String,
    pub remote_socket: Option<String>,
}

pub(super) fn fingerprint(key: &russh::keys::PublicKey) -> String {
    key.fingerprint(HashAlg::Sha256).to_string()
}

/// Accepts only the pinned host key, and records the one presented.
struct Checker {
    pinned: Option<String>,
    seen: Arc<Mutex<Option<String>>>,
}

impl client::Handler for Checker {
    type Error = russh::Error;

    async fn check_server_key(
        &mut self,
        key: &PublicKeyOrCertificate,
    ) -> Result<bool, Self::Error> {
        let PublicKeyOrCertificate::PublicKey { key, .. } = key else {
            return Ok(false);
        };
        let presented = fingerprint(key);
        let trusted = self.pinned.as_deref() == Some(presented.as_str());
        *self.seen.lock().unwrap_or_else(|e| e.into_inner()) = Some(presented);
        Ok(trusted)
    }
}

type Session = Handle<Checker>;

/// Opens an SSH session that trusts only `pinned`, and returns the fingerprint
/// the host presented alongside any failure.
async fn handshake(
    hostname: &str,
    port: u16,
    pinned: Option<String>,
) -> (Result<Session, RexHostProblem>, Option<String>) {
    let seen = Arc::new(Mutex::new(None));
    let checker = Checker {
        pinned: pinned.clone(),
        seen: seen.clone(),
    };
    let config = Arc::new(client::Config {
        inactivity_timeout: None,
        keepalive_interval: Some(Duration::from_secs(15)),
        keepalive_max: 3,
        nodelay: true,
        ..Default::default()
    });
    let result = tokio::time::timeout(
        CONNECT_DEADLINE,
        client::connect(config, (hostname, port), checker),
    )
    .await;
    let presented = seen.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let session = match result {
        Ok(Ok(session)) => Ok(session),
        _ => Err(match (&presented, &pinned) {
            (Some(presented), Some(pinned)) if presented != pinned => {
                RexHostProblem::HostKeyChanged
            }
            (Some(_), None) => RexHostProblem::HostKeyUnknown,
            _ => RexHostProblem::Unreachable,
        }),
    };
    (session, presented)
}

/// The host-key fingerprint the host presents. The handshake stops there.
pub(super) async fn probe(hostname: &str, port: u16) -> Result<String, RexHostProblem> {
    match handshake(hostname, port, None).await {
        (_, Some(presented)) => Ok(presented),
        (Err(problem), None) => Err(problem),
        (Ok(_), None) => Err(RexHostProblem::Unreachable),
    }
}

async fn connect(target: &Target) -> Result<Session, RexHostProblem> {
    let (session, _) = handshake(
        &target.hostname,
        target.port,
        Some(target.fingerprint.clone()),
    )
    .await;
    let mut session = session?;
    let hash = tokio::time::timeout(CONNECT_DEADLINE, session.best_supported_rsa_hash())
        .await
        .ok()
        .and_then(Result::ok)
        .flatten()
        .flatten();
    let key = PrivateKeyWithHashAlg::new(target.key.clone(), hash);
    match tokio::time::timeout(
        CONNECT_DEADLINE,
        session.authenticate_publickey(target.username.clone(), key),
    )
    .await
    {
        Ok(Ok(AuthResult::Success)) => Ok(session),
        Ok(Ok(AuthResult::Failure { .. })) => Err(RexHostProblem::AuthFailed),
        _ => Err(RexHostProblem::Unreachable),
    }
}

/// Runs `rex server start --json` on the host and returns its socket path.
async fn discover(session: &Session) -> Result<String, RexHostProblem> {
    let run = async {
        let mut channel = session.channel_open_session().await.ok()?;
        channel.exec(true, DISCOVER_COMMAND).await.ok()?;
        let mut output = Vec::new();
        let mut status = None;
        while let Some(message) = channel.wait().await {
            match message {
                ChannelMsg::Data { data } => {
                    if output.len() + data.len() > MAX_DISCOVERY_OUTPUT {
                        return None;
                    }
                    output.extend_from_slice(&data);
                }
                ChannelMsg::ExitStatus { exit_status } => status = Some(exit_status),
                ChannelMsg::Close => break,
                _ => {}
            }
        }
        (status == Some(0)).then_some(output)
    };
    let output = tokio::time::timeout(DISCOVER_DEADLINE, run)
        .await
        .ok()
        .flatten()
        .ok_or(RexHostProblem::RexUnavailable)?;
    let output = String::from_utf8(output).map_err(|_| RexHostProblem::RexUnavailable)?;
    super::endpoint_socket(&output)
        .map(|path| path.to_string_lossy().into_owned())
        .map_err(|_| RexHostProblem::RexUnavailable)
}

/// A running bridge. Dropping it stops accepting and closes the SSH session.
pub(super) struct Bridge {
    _directory: tempfile::TempDir,
    path: PathBuf,
    accept: JoinHandle<()>,
}

impl Bridge {
    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn alive(&self) -> bool {
        !self.accept.is_finished()
    }

    /// Connects, discovers the remote socket, and starts listening. Runs on
    /// `runtime`; the caller blocks for at most the connect and discovery
    /// deadlines.
    pub fn open(runtime: &runtime::Handle, target: Target) -> Result<Self, RexHostProblem> {
        let (send, receive) = std::sync::mpsc::channel();
        runtime.spawn(async move {
            let _ = send.send(Self::start(target).await);
        });
        receive
            .recv_timeout(CONNECT_DEADLINE * 3 + DISCOVER_DEADLINE)
            .unwrap_or(Err(RexHostProblem::Unreachable))
    }

    async fn start(target: Target) -> Result<Self, RexHostProblem> {
        let session = connect(&target).await?;
        let remote = match &target.remote_socket {
            Some(remote) => remote.clone(),
            None => discover(&session).await?,
        };
        let directory = private_directory().map_err(|_| RexHostProblem::RexUnavailable)?;
        let path = directory.path().join("rex.sock");
        let listener = UnixListener::bind(&path).map_err(|_| RexHostProblem::RexUnavailable)?;
        restrict(&path, 0o600).map_err(|_| RexHostProblem::RexUnavailable)?;
        let session = Arc::new(AsyncMutex::new(Arc::new(session)));
        let accept = tokio::spawn(async move {
            while let Ok((mut local, _)) = listener.accept().await {
                let session = session.clone();
                let target = target.clone();
                let remote = remote.clone();
                tokio::spawn(async move {
                    let Some(session) = current(&session, &target).await else {
                        return;
                    };
                    let Ok(channel) = session.channel_open_direct_streamlocal(remote).await else {
                        return;
                    };
                    let mut channel = channel.into_stream();
                    let _ = tokio::io::copy_bidirectional(&mut local, &mut channel).await;
                });
            }
        });
        Ok(Self {
            _directory: directory,
            path,
            accept,
        })
    }
}

impl Drop for Bridge {
    fn drop(&mut self) {
        self.accept.abort();
    }
}

/// The live SSH session, reopened with the same pinned key when it dropped.
async fn current(slot: &AsyncMutex<Arc<Session>>, target: &Target) -> Option<Arc<Session>> {
    let mut session = slot.lock().await;
    if session.is_closed() {
        *session = Arc::new(connect(target).await.ok()?);
    }
    Some(session.clone())
}

fn private_directory() -> io::Result<tempfile::TempDir> {
    let directory = tempfile::Builder::new()
        .prefix("lapis-rex-")
        .tempdir_in(std::env::temp_dir())?;
    restrict(directory.path(), 0o700)?;
    Ok(directory)
}

fn restrict(path: &Path, mode: u32) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))
    }
    #[cfg(not(unix))]
    {
        let _ = (path, mode);
        Err(io::Error::other("Rex hosts need Unix sockets"))
    }
}

/// Probes on `runtime`, blocking the caller for at most the connect deadline.
pub(super) fn probe_blocking(
    runtime: &runtime::Handle,
    hostname: String,
    port: u16,
) -> Result<String, RexHostProblem> {
    let (send, receive) = std::sync::mpsc::channel();
    runtime.spawn(async move {
        let _ = send.send(probe(&hostname, port).await);
    });
    receive
        .recv_timeout(CONNECT_DEADLINE * 2)
        .unwrap_or(Err(RexHostProblem::Unreachable))
}

/// A new Ed25519 key, from the operating system's random source, carrying
/// the host's `comment` in its public key.
pub(super) fn generate_key(comment: &str) -> io::Result<PrivateKey> {
    use russh::keys::ssh_key::private::{Ed25519Keypair, KeypairData};
    let mut seed = zeroize::Zeroizing::new([0u8; 32]);
    getrandom::fill(seed.as_mut()).map_err(|_| io::Error::other("No random source"))?;
    let pair = Ed25519Keypair::from_seed(&seed);
    PrivateKey::new(KeypairData::Ed25519(pair), comment)
        .map_err(|_| io::Error::other("Key generation failed"))
}

/// Parses an unencrypted private key; an encrypted one is refused.
pub(super) fn import_key(text: &str) -> Option<PrivateKey> {
    let key = russh::keys::decode_secret_key(text.trim(), None).ok()?;
    (!key.is_encrypted()).then_some(key)
}

pub(super) fn encode_key(key: &PrivateKey) -> io::Result<zeroize::Zeroizing<String>> {
    key.to_openssh(russh::keys::ssh_key::LineEnding::LF)
        .map_err(|_| io::Error::other("Key could not be encoded"))
}

pub(super) fn public_key(key: &PrivateKey) -> String {
    key.public_key().to_openssh().unwrap_or_default()
}
