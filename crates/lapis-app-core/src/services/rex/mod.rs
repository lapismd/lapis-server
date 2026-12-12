//! Transport-neutral Rex multiplexer mirroring (SRV-HST-029, SRV-HST-030).
//!
//! One `lapis-terminal-rex` provider serves each [`Rex`]. Each client holds
//! the Rex sessions it attached; a session stays mirrored while any client
//! holds it, and a client reaches only panes of sessions it holds. Hosts
//! choose the client identity (`C`): the server uses one ID per vault client,
//! and a desktop window may use its own. Hosts also resolve a new session's
//! working directory inside the vault they admitted, through the `root`
//! callback that [`Rex::command`] takes.
mod hosts;
mod ssh;

pub use hosts::{MAX_HOSTS, RexHostCustody, RexHosts};

use super::{Error, Result};
use lapis_app_protocol::{
    ErrorCode,
    terminal::{
        MuxBounds, MuxClaim, MuxCommand, MuxDirection, MuxEvent, MuxEvents, MuxLocation,
        MuxOutputs, MuxSide, MuxStreamOutput, MuxValue, TerminalOutput,
    },
};
use lapis_terminal_rex::{
    MuxClaimMode, MuxCreateSession, MuxDirection as RexDirection, MuxRect, MuxSize, MuxSplitSide,
    RexProvider,
};
use std::{
    collections::{HashMap, HashSet},
    hash::Hash,
    io,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard},
    time::Duration,
};
use uuid::Uuid;

/// The operator setting that enables Rex mirroring through an existing socket.
pub const REX_SOCKET_ENV: &str = "LAPIS_SERVER_REX_SOCKET";
/// The operator setting naming a `rex` executable that starts the server on demand.
pub const REX_COMMAND_ENV: &str = "LAPIS_SERVER_REX_COMMAND";
/// The operator setting naming the local end of an SSH forward to a Rex Server
/// on another machine (`ssh -L <this>:<remote rex socket>`).
pub const REX_FORWARDED_SOCKET_ENV: &str = "LAPIS_SERVER_REX_FORWARDED_SOCKET";
/// How long `rex server start --json` may run before it reads as unavailable.
pub const START_DEADLINE: Duration = Duration::from_secs(20);
/// The longest one output or event read waits; longer waits are clamped.
pub const MAX_WAIT: Duration = Duration::from_secs(1);
/// Output bytes one multi-pane frame may carry, as one pane read does.
const MAX_FRAME_BYTES: usize = 32 * 1024;

/// Opens a connected provider. It runs on first use and after a shutdown.
pub type Connector = Arc<dyn Fn() -> io::Result<RexProvider> + Send + Sync>;

/// Where a Rex Server is reached, as explicit values. Every path MUST be
/// absolute; [`Rex::new`] refuses a relative one.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub enum RexConnection {
    /// Rex mirroring is off: `status` reports it unavailable.
    #[default]
    Disabled,
    /// An existing Rex Server's primary Unix socket.
    Socket(PathBuf),
    /// A `rex` executable that `rex server start --json` runs on demand, when
    /// `socket` is absent or does not accept a connection.
    Command {
        command: PathBuf,
        socket: Option<PathBuf>,
    },
    /// The local end of an SSH forward to a Rex Server on another machine.
    /// It never falls back to a local Rex.
    Forwarded(PathBuf),
}

/// One Rex Server's mirror, with per-client session holds.
pub struct Rex<C = Uuid> {
    connector: Option<Connector>,
    /// Set when a forwarded Rex is configured; a local one otherwise.
    forwarded: bool,
    provider: Mutex<Option<Arc<RexProvider>>>,
    /// Rex session ID to the clients holding it.
    holds: Mutex<HashMap<String, HashSet<C>>>,
}

impl<C> Default for Rex<C> {
    fn default() -> Self {
        Self {
            connector: None,
            forwarded: false,
            provider: Mutex::default(),
            holds: Mutex::default(),
        }
    }
}

fn error(code: ErrorCode, message: &str) -> Error {
    Error::new(code, message)
}

fn unavailable() -> Error {
    error(ErrorCode::NotFound, "Rex is not enabled on this server")
}

fn not_held() -> Error {
    error(ErrorCode::NotFound, "Rex session is not attached")
}

fn failure(error_: io::Error) -> Error {
    use io::ErrorKind as K;
    let code = match error_.kind() {
        K::InvalidInput => ErrorCode::InvalidRequest,
        K::NotFound => ErrorCode::NotFound,
        K::PermissionDenied => ErrorCode::PermissionDenied,
        K::WouldBlock | K::TimedOut => ErrorCode::Busy,
        K::NotConnected | K::BrokenPipe => ErrorCode::Closed,
        _ => ErrorCode::Io,
    };
    // Provider messages carry only Rex error codes, never tokens or tickets.
    error(code, &error_.to_string())
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

fn json<T: serde::Serialize>(value: &T) -> Result<serde_json::Value> {
    serde_json::to_value(value).map_err(|_| error(ErrorCode::Io, "Rex reply could not be encoded"))
}

fn direction(direction: MuxDirection) -> RexDirection {
    match direction {
        MuxDirection::Row => RexDirection::Row,
        MuxDirection::Column => RexDirection::Column,
    }
}

fn side(side: MuxSide) -> MuxSplitSide {
    match side {
        MuxSide::Before => MuxSplitSide::Before,
        MuxSide::After => MuxSplitSide::After,
    }
}

fn rect(bounds: MuxBounds) -> MuxRect {
    MuxRect {
        x: bounds.x,
        y: bounds.y,
        width: bounds.width,
        height: bounds.height,
    }
}

/// Runs `rex server start --json`, which starts a detached server for this
/// process's user unless one runs already, and returns its primary Unix socket.
pub fn start_server(command: &Path, deadline: Duration) -> io::Result<PathBuf> {
    use std::{io::Read as _, process::Stdio, time::Instant};
    let mut child = std::process::Command::new(command)
        .args(["server", "start", "--json"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let started = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if started.elapsed() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "rex server start did not finish",
            ));
        }
        std::thread::sleep(Duration::from_millis(25));
    };
    let mut output = String::new();
    if let Some(stdout) = child.stdout.take() {
        stdout.take(64 * 1024).read_to_string(&mut output)?;
    }
    if !status.success() {
        return Err(io::Error::other("rex server start failed"));
    }
    endpoint_socket(&output)
}

/// The socket path of the `endpoint` that `rex server start --json` reports.
pub fn endpoint_socket(output: &str) -> io::Result<PathBuf> {
    let invalid = || {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "rex server start gave no Unix socket",
        )
    };
    let reply: serde_json::Value = serde_json::from_str(output).map_err(|_| invalid())?;
    let path = reply["endpoint"]
        .as_str()
        .and_then(|endpoint| endpoint.strip_prefix("unix://"))
        .map(PathBuf::from)
        .ok_or_else(invalid)?;
    if path.is_absolute() {
        Ok(path)
    } else {
        Err(invalid())
    }
}

fn absolute(path: &Path, what: &str) -> io::Result<()> {
    if path.is_absolute() {
        Ok(())
    } else {
        Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("{what} must be an absolute path"),
        ))
    }
}

impl RexConnection {
    /// Reads the server's operator settings ([`REX_SOCKET_ENV`],
    /// [`REX_COMMAND_ENV`], [`REX_FORWARDED_SOCKET_ENV`]); an empty value is
    /// unset. With none set, Rex stays disabled.
    pub fn from_env(
        socket: Option<&std::ffi::OsStr>,
        command: Option<&std::ffi::OsStr>,
        forwarded: Option<&std::ffi::OsStr>,
    ) -> io::Result<Self> {
        let absolute = |value: Option<&std::ffi::OsStr>, name: &str| {
            value
                .filter(|value| !value.is_empty())
                .map(|value| {
                    let path = PathBuf::from(value);
                    if path.is_absolute() {
                        Ok(path)
                    } else {
                        Err(io::Error::other(format!("{name} must be an absolute path")))
                    }
                })
                .transpose()
        };
        let socket = absolute(socket, REX_SOCKET_ENV)?;
        let command = absolute(command, REX_COMMAND_ENV)?;
        if let Some(forwarded) = absolute(forwarded, REX_FORWARDED_SOCKET_ENV)? {
            // A forwarded Rex never falls back to a local one, so a dropped
            // tunnel cannot swap in another machine.
            if socket.is_some() || command.is_some() {
                return Err(io::Error::other(format!(
                    "{REX_FORWARDED_SOCKET_ENV} cannot be combined with {REX_SOCKET_ENV} or {REX_COMMAND_ENV}"
                )));
            }
            return Ok(Self::Forwarded(forwarded));
        }
        Ok(match (socket, command) {
            (None, None) => Self::Disabled,
            (Some(socket), None) => Self::Socket(socket),
            (socket, Some(command)) => Self::Command { command, socket },
        })
    }
}

impl<C: Clone + Eq + Hash> Rex<C> {
    /// A Rex mirror for explicit connection values.
    pub fn new(connection: RexConnection) -> io::Result<Self> {
        Ok(match connection {
            RexConnection::Disabled => Self::default(),
            RexConnection::Socket(socket) => {
                absolute(&socket, "The Rex socket")?;
                Self::with_connector(Arc::new(move || RexProvider::connect(&socket)))
            }
            RexConnection::Command { command, socket } => {
                absolute(&command, "The rex command")?;
                if let Some(socket) = &socket {
                    absolute(socket, "The Rex socket")?;
                }
                Self::with_connector(Arc::new(move || {
                    if let Some(socket) = &socket
                        && let Ok(provider) = RexProvider::connect(socket)
                    {
                        return Ok(provider);
                    }
                    let endpoint = start_server(&command, START_DEADLINE)?;
                    RexProvider::connect(socket.as_deref().unwrap_or(&endpoint))
                }))
            }
            RexConnection::Forwarded(forwarded) => {
                absolute(&forwarded, "The forwarded Rex socket")?;
                Self::with_forwarded_connector(Arc::new(move || {
                    RexProvider::connect_forwarded(&forwarded)
                }))
            }
        })
    }

    /// Reads the server's operator settings, as [`RexConnection::from_env`]
    /// does. With none set, Rex stays disabled.
    pub fn from_env(
        socket: Option<&std::ffi::OsStr>,
        command: Option<&std::ffi::OsStr>,
        forwarded: Option<&std::ffi::OsStr>,
    ) -> io::Result<Self> {
        Self::new(RexConnection::from_env(socket, command, forwarded)?)
    }

    /// Enables a Rex Server on this machine with a custom connector.
    pub fn with_connector(connector: Connector) -> Self {
        Self {
            connector: Some(connector),
            ..Self::default()
        }
    }

    /// Enables a Rex Server on another machine behind an SSH forward.
    pub fn with_forwarded_connector(connector: Connector) -> Self {
        Self {
            connector: Some(connector),
            forwarded: true,
            ..Self::default()
        }
    }

    /// Whether a connection is configured; never dials Rex.
    pub fn enabled(&self) -> bool {
        self.connector.is_some()
    }

    /// Whether the configured Rex is forwarded from another machine.
    pub fn forwarded(&self) -> bool {
        self.forwarded
    }

    /// The process provider, connected on first use.
    fn provider(&self) -> Result<Arc<RexProvider>> {
        let connector = self.connector.as_ref().ok_or_else(unavailable)?;
        let mut provider = lock(&self.provider);
        if let Some(provider) = provider.as_ref() {
            return Ok(provider.clone());
        }
        let connected = Arc::new(
            connector().map_err(|_| error(ErrorCode::Closed, "Rex Server is unavailable"))?,
        );
        *provider = Some(connected.clone());
        Ok(connected)
    }

    /// The connected Rex Server's host ID; never dials Rex.
    pub fn host_id(&self) -> Option<String> {
        lock(&self.provider)
            .as_ref()
            .and_then(|provider| provider.host_id())
    }

    fn window_moves(&self) -> Option<bool> {
        lock(&self.provider)
            .as_ref()
            .map(|p| p.supports_window_moves())
    }

    /// Connects the provider now, if it is not connected.
    pub fn connect(&self) -> Result<()> {
        self.provider().map(|_| ())
    }

    fn holds(&self, client: &C, session: &str) -> bool {
        lock(&self.holds)
            .get(session)
            .is_some_and(|holders| holders.contains(client))
    }

    fn require(&self, client: &C, session: &str) -> Result<Arc<RexProvider>> {
        if !self.enabled() {
            return Err(unavailable());
        }
        if !self.holds(client, session) {
            return Err(not_held());
        }
        self.provider()
    }

    /// Sessions the client holds.
    fn held(&self, client: &C) -> Vec<String> {
        lock(&self.holds)
            .iter()
            .filter(|(_, holders)| holders.contains(client))
            .map(|(session, _)| session.clone())
            .collect()
    }

    /// A stream belongs to the client only through a session it holds.
    fn require_stream(&self, client: &C, stream: Uuid) -> Result<Arc<RexProvider>> {
        if !self.enabled() {
            return Err(unavailable());
        }
        let sessions = self.held(client);
        let provider = self.provider()?;
        let owned = sessions.iter().any(|session| {
            provider.view(session).is_ok_and(|view| {
                view.panes
                    .values()
                    .any(|pane| pane.stream_id == Some(stream))
            })
        });
        if !owned {
            return Err(error(ErrorCode::NotFound, "Rex pane is not attached"));
        }
        Ok(provider)
    }

    /// Output for several panes on one wait, at most [`MAX_WAIT`]. A stream
    /// the client does not reach through a held session reads as gone, like a
    /// closed pane. One reply carries at most 32 KiB of output.
    pub fn outputs(
        &self,
        client: &C,
        streams: &[(Uuid, u64)],
        wait: Duration,
    ) -> Result<MuxOutputs> {
        if !self.enabled() {
            return Err(unavailable());
        }
        let sessions = self.held(client);
        if sessions.is_empty() {
            return Err(error(ErrorCode::NotFound, "Rex pane is not attached"));
        }
        let provider = self.provider()?;
        let owned: HashSet<Uuid> = sessions
            .iter()
            .filter_map(|session| provider.view(session).ok())
            .flat_map(|view| {
                view.panes
                    .into_values()
                    .filter_map(|pane| pane.stream_id)
                    .collect::<Vec<_>>()
            })
            .collect();
        let gone: Vec<MuxStreamOutput> = streams
            .iter()
            .filter(|(stream, _)| !owned.contains(stream))
            .map(|&(stream_id, _)| MuxStreamOutput {
                stream_id,
                output: None,
            })
            .collect();
        if !gone.is_empty() {
            return Ok(MuxOutputs { outputs: gone });
        }
        let read = provider
            .read_streams(streams, wait.min(MAX_WAIT))
            .map_err(failure)?;
        // One frame carries at most MAX_FRAME_BYTES of output; a pane left
        // out keeps its cursor and is answered on the next read.
        let mut budget = MAX_FRAME_BYTES;
        let read: Vec<_> = read
            .into_iter()
            .filter(|(_, output)| {
                let size = output.as_ref().map_or(0, |output| output.bytes.len());
                if size == 0 {
                    return true;
                }
                if size > budget && budget < MAX_FRAME_BYTES {
                    return false;
                }
                budget = budget.saturating_sub(size);
                true
            })
            .collect();
        Ok(MuxOutputs {
            outputs: read
                .into_iter()
                .map(|(stream_id, output)| MuxStreamOutput {
                    stream_id,
                    output: output.map(|output| TerminalOutput {
                        cursor: output.cursor,
                        bytes: output.bytes,
                        truncated: output.truncated,
                        running: output.running,
                        exit_code: output.exit_code,
                    }),
                })
                .collect(),
        })
    }

    /// Runs one mux command for `client`. `root` resolves a new local
    /// session's working directory, given as the request's `cwd`, inside the
    /// vault the host admitted for that client; a forwarded Rex never calls it.
    pub fn command(
        &self,
        client: &C,
        root: impl FnOnce(Option<&str>) -> Result<PathBuf>,
        command: MuxCommand,
    ) -> Result<MuxValue> {
        use MuxCommand as C;
        let done = |result: io::Result<()>| result.map(|()| MuxValue::Done {}).map_err(failure);
        Ok(match command {
            C::Status {} => MuxValue::Status {
                available: self.enabled(),
                window_moves: self.window_moves(),
                location: self.enabled().then_some(if self.forwarded {
                    MuxLocation::Forwarded
                } else {
                    MuxLocation::Local
                }),
                // Status reports only a connected provider; it never dials Rex.
                host_id: self.host_id(),
            },
            C::ListSessions {} => {
                if !self.enabled() {
                    return Err(unavailable());
                }
                let sessions = self.provider()?.list_sessions().map_err(failure)?;
                MuxValue::Sessions {
                    sessions: sessions.iter().map(json).collect::<Result<_>>()?,
                }
            }
            C::CreateSession {
                label,
                cwd,
                cols,
                rows,
            } => {
                if !self.enabled() {
                    return Err(unavailable());
                }
                let size = match (cols, rows) {
                    (None, None) => None,
                    (Some(cols), Some(rows)) => Some(MuxSize { cols, rows }),
                    _ => {
                        return Err(error(
                            ErrorCode::InvalidRequest,
                            "Give both columns and rows",
                        ));
                    }
                };
                // A vault path names this machine; it means nothing to a
                // forwarded Rex, which uses its own user's default.
                let cwd = if self.forwarded {
                    if cwd.is_some() {
                        return Err(error(
                            ErrorCode::InvalidRequest,
                            "A forwarded Rex Server takes no working directory",
                        ));
                    }
                    None
                } else {
                    Some(root(cwd.as_deref())?.to_string_lossy().into_owned())
                };
                let options = MuxCreateSession { label, cwd, size };
                let session = self.provider()?.create_session(&options).map_err(failure)?;
                MuxValue::Session {
                    session: json(&session)?,
                }
            }
            C::Attach { session_id } => {
                if !self.enabled() {
                    return Err(unavailable());
                }
                let provider = self.provider()?;
                let view = provider.attach(&session_id).map_err(failure)?;
                lock(&self.holds)
                    .entry(session_id)
                    .or_default()
                    .insert(client.clone());
                MuxValue::View {
                    view: json(&view)?,
                    window_moves: Some(provider.supports_window_moves()),
                }
            }
            C::Detach { session_id } => {
                if !self.enabled() {
                    return Err(unavailable());
                }
                self.release_session(client, &session_id)?;
                MuxValue::Done {}
            }
            C::View { session_id } => {
                let provider = self.require(client, &session_id)?;
                let view = provider.view(&session_id).map_err(failure)?;
                MuxValue::View {
                    view: json(&view)?,
                    window_moves: Some(provider.supports_window_moves()),
                }
            }
            C::NewWindow { session_id, label } => MuxValue::Window {
                window_id: self
                    .require(client, &session_id)?
                    .new_window(&session_id, label.as_deref())
                    .map_err(failure)?,
            },
            C::MoveWindow {
                session_id,
                window_id,
                to_session_id,
                before_window_id,
            } => {
                let provider = self.require(client, &session_id)?;
                self.require(client, &to_session_id)?;
                done(provider.move_window(
                    &session_id,
                    &window_id,
                    &to_session_id,
                    before_window_id.as_deref(),
                ))?
            }
            C::CloseWindow {
                session_id,
                window_id,
            } => done(
                self.require(client, &session_id)?
                    .close_window(&session_id, &window_id),
            )?,
            C::RenameSession { session_id, label } => done(
                self.require(client, &session_id)?
                    .rename_session(&session_id, &label),
            )?,
            C::RenameWindow {
                session_id,
                window_id,
                label,
            } => done(self.require(client, &session_id)?.rename_window(
                &session_id,
                &window_id,
                &label,
            ))?,
            C::Split {
                session_id,
                anchor_pane_id,
                direction: dir,
                side: at,
                ratio,
            } => MuxValue::Pane {
                pane_id: self
                    .require(client, &session_id)?
                    .split(
                        &session_id,
                        &anchor_pane_id,
                        direction(dir),
                        side(at),
                        ratio,
                    )
                    .map_err(failure)?,
            },
            C::ClosePane {
                session_id,
                pane_id,
            } => done(
                self.require(client, &session_id)?
                    .close_pane(&session_id, &pane_id),
            )?,
            C::ResizeSplit {
                session_id,
                direction: dir,
                before_pane_id,
                after_pane_id,
                ratio,
            } => done(self.require(client, &session_id)?.resize_split(
                &session_id,
                direction(dir),
                &before_pane_id,
                &after_pane_id,
                ratio,
            ))?,
            C::FocusPane {
                session_id,
                pane_id,
            } => done(
                self.require(client, &session_id)?
                    .focus_pane(&session_id, &pane_id),
            )?,
            C::ZoomPane {
                session_id,
                pane_id,
                zoomed,
            } => done(
                self.require(client, &session_id)?
                    .zoom_pane(&session_id, &pane_id, zoomed),
            )?,
            C::ClaimPane {
                session_id,
                pane_id,
                mode,
            } => done(self.require(client, &session_id)?.claim_pane(
                &session_id,
                &pane_id,
                match mode {
                    MuxClaim::Take => MuxClaimMode::Take,
                    MuxClaim::Release => MuxClaimMode::Release,
                },
            ))?,
            C::FloatPane {
                session_id,
                pane_id,
                floating,
                bounds,
            } => done(self.require(client, &session_id)?.float_pane(
                &session_id,
                &pane_id,
                floating,
                bounds.map(rect),
            ))?,
            C::MoveLayer {
                session_id,
                layer_id,
                bounds,
            } => done(self.require(client, &session_id)?.move_layer(
                &session_id,
                &layer_id,
                rect(bounds),
            ))?,
            C::MovePane {
                session_id,
                pane_id,
                target_pane_id,
                direction: dir,
                side: at,
            } => done(self.require(client, &session_id)?.move_pane(
                &session_id,
                &pane_id,
                &target_pane_id,
                direction(dir),
                side(at),
            ))?,
            C::MinimizeLayer {
                session_id,
                layer_id,
                minimized,
            } => done(self.require(client, &session_id)?.minimize_layer(
                &session_id,
                &layer_id,
                minimized,
            ))?,
            C::Write { stream_id, data } => done(
                self.require_stream(client, stream_id)?
                    .write(stream_id, data.as_bytes()),
            )?,
            C::Resize {
                stream_id,
                cols,
                rows,
            } => done(
                self.require_stream(client, stream_id)?
                    .resize(stream_id, cols, rows),
            )?,
        })
    }

    /// View events for sessions this client holds, waiting at most
    /// [`MAX_WAIT`].
    pub fn events(&self, client: &C, cursor: u64, wait: Duration) -> Result<MuxEvents> {
        if !self.enabled() {
            return Err(unavailable());
        }
        let read = self.provider()?.events(cursor, wait.min(MAX_WAIT));
        Ok(MuxEvents {
            cursor: read.cursor,
            events: read
                .events
                .into_iter()
                .filter(|event| self.holds(client, &event.session_id))
                .map(|event| MuxEvent {
                    program: event.pane_id.as_ref().map(|_| {
                        serde_json::to_value(&event.program).unwrap_or(serde_json::Value::Null)
                    }),
                    pane_id: event.pane_id,
                    session_id: event.session_id,
                    revision: event.revision,
                    closed: event.closed,
                })
                .collect(),
            truncated: read.truncated,
            available: read.available,
        })
    }

    fn release_session(&self, client: &C, session: &str) -> Result<()> {
        let last = {
            let mut holds = lock(&self.holds);
            let Some(holders) = holds.get_mut(session) else {
                return Ok(());
            };
            holders.remove(client);
            let last = holders.is_empty();
            if last {
                holds.remove(session);
            }
            last
        };
        if !last {
            return Ok(());
        }
        match lock(&self.provider).clone() {
            Some(provider) => provider.detach(session).map_err(failure),
            None => Ok(()),
        }
    }

    /// Releases every session a retired client held, without closing Rex
    /// windows or blocks.
    pub fn release(&self, client: &C) {
        let sessions: Vec<String> = lock(&self.holds)
            .iter()
            .filter(|(_, holders)| holders.contains(client))
            .map(|(session, _)| session.clone())
            .collect();
        for session in sessions {
            let _ = self.release_session(client, &session);
        }
    }

    /// Drops every hold and closes the provider; the next use reconnects.
    pub fn shutdown(&self) {
        lock(&self.holds).clear();
        if let Some(provider) = lock(&self.provider).take() {
            let _ = provider.close();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsStr;

    fn os(value: &str) -> Option<&OsStr> {
        Some(OsStr::new(value))
    }

    #[test]
    fn a_forwarded_socket_stands_alone() {
        let rex = Rex::<Uuid>::from_env(None, None, os("/run/lapis/rex.sock")).unwrap();
        assert!(rex.enabled() && rex.forwarded);
        for (socket, command) in [
            (os("/run/rex.sock"), None),
            (None, os("/usr/local/bin/rex")),
            (os("/run/rex.sock"), os("/usr/local/bin/rex")),
        ] {
            let error = Rex::<Uuid>::from_env(socket, command, os("/run/lapis/rex.sock"))
                .err()
                .expect("a forwarded socket never combines with a local Rex");
            assert!(
                error.to_string().contains(REX_FORWARDED_SOCKET_ENV),
                "{error}"
            );
        }
        assert!(
            Rex::<Uuid>::from_env(None, None, os("rex.sock")).is_err(),
            "absolute only"
        );
        let empty = Rex::<Uuid>::from_env(None, None, os("")).unwrap();
        assert!(!empty.enabled());
        let local = Rex::<Uuid>::from_env(os("/run/rex.sock"), None, None).unwrap();
        assert!(local.enabled() && !local.forwarded);
    }

    #[test]
    fn explicit_connections_need_absolute_paths() {
        let relative = PathBuf::from("rex.sock");
        for connection in [
            RexConnection::Socket(relative.clone()),
            RexConnection::Forwarded(relative.clone()),
            RexConnection::Command {
                command: relative.clone(),
                socket: None,
            },
            RexConnection::Command {
                command: PathBuf::from("/usr/local/bin/rex"),
                socket: Some(relative.clone()),
            },
        ] {
            let error = Rex::<()>::new(connection).err().expect("absolute only");
            assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
        }
        assert!(!Rex::<()>::new(RexConnection::Disabled).unwrap().enabled());
        let local = Rex::<()>::new(RexConnection::Socket("/run/rex.sock".into())).unwrap();
        assert!(local.enabled() && !local.forwarded());
        let command = Rex::<()>::new(RexConnection::Command {
            command: "/usr/local/bin/rex".into(),
            socket: None,
        })
        .unwrap();
        assert!(command.enabled() && !command.forwarded());
        let forwarded =
            Rex::<()>::new(RexConnection::Forwarded("/run/lapis/rex.sock".into())).unwrap();
        assert!(forwarded.enabled() && forwarded.forwarded());
    }

    #[test]
    fn settings_become_explicit_connections() {
        assert_eq!(
            RexConnection::from_env(os("/run/rex.sock"), os("/usr/local/bin/rex"), None).unwrap(),
            RexConnection::Command {
                command: "/usr/local/bin/rex".into(),
                socket: Some("/run/rex.sock".into()),
            }
        );
        assert_eq!(
            RexConnection::from_env(None, None, None).unwrap(),
            RexConnection::Disabled
        );
    }

    #[test]
    fn a_refused_forwarded_socket_reads_as_unavailable() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("rex.sock");
        std::fs::write(&path, b"").unwrap();
        let rex = Rex::<Uuid>::from_env(None, None, Some(path.as_os_str())).unwrap();
        let error = rex.provider().err().expect("not a socket");
        assert_eq!(error.0.message, "Rex Server is unavailable");
        assert!(!error.0.message.contains(&*path.to_string_lossy()));
    }
}
