use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use ts_rs::TS;
use uuid::Uuid;

#[derive(Clone, Debug, Deserialize, Serialize, JsonSchema, TS)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
#[ts(tag = "kind", rename_all = "snake_case")]
pub enum TerminalCommand {
    Create {
        cwd: Option<String>,
        cols: u16,
        rows: u16,
    },
    Write {
        session_id: Uuid,
        data: String,
    },
    Resize {
        session_id: Uuid,
        cols: u16,
        rows: u16,
    },
    Stop {
        session_id: Uuid,
    },
    CloseAll {},
}
#[derive(Clone, Debug, Deserialize, Serialize, JsonSchema, TS)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
#[ts(tag = "kind", rename_all = "snake_case")]
pub enum TerminalValue {
    Created { session_id: Uuid },
    Done {},
}
#[derive(Clone, Debug, Deserialize, Serialize, JsonSchema, TS)]
#[serde(deny_unknown_fields)]
pub struct TerminalOutput {
    #[ts(type = "number")]
    pub cursor: u64,
    pub bytes: Vec<u8>,
    pub truncated: bool,
    pub running: bool,
    pub exit_code: Option<i32>,
}

/// Layout direction for Rex mux commands: `row` side by side, `column` stacked.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, JsonSchema, TS, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
#[ts(rename_all = "snake_case")]
pub enum MuxDirection {
    Row,
    Column,
}
#[derive(Clone, Copy, Debug, Deserialize, Serialize, JsonSchema, TS, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
#[ts(rename_all = "snake_case")]
pub enum MuxSide {
    Before,
    After,
}
#[derive(Clone, Copy, Debug, Deserialize, Serialize, JsonSchema, TS, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
#[ts(rename_all = "snake_case")]
pub enum MuxClaim {
    Take,
    Release,
}
/// A rectangle as fractions of the window.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, JsonSchema, TS, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct MuxBounds {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}
/// A command for the optional Rex multiplexer provider (SRV-HST-029).
#[derive(Clone, Debug, Deserialize, Serialize, JsonSchema, TS)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
#[ts(tag = "kind", rename_all = "snake_case")]
pub enum MuxCommand {
    Status {},
    ListSessions {},
    CreateSession {
        label: Option<String>,
        /// Vault-relative working directory.
        cwd: Option<String>,
        cols: Option<u16>,
        rows: Option<u16>,
    },
    Attach {
        session_id: String,
    },
    Detach {
        session_id: String,
    },
    View {
        session_id: String,
    },
    NewWindow {
        session_id: String,
        label: Option<String>,
    },
    MoveWindow {
        session_id: String,
        window_id: String,
        to_session_id: String,
        before_window_id: Option<String>,
    },
    CloseWindow {
        session_id: String,
        window_id: String,
    },
    RenameSession {
        session_id: String,
        label: String,
    },
    RenameWindow {
        session_id: String,
        window_id: String,
        label: String,
    },
    Split {
        session_id: String,
        anchor_pane_id: String,
        direction: MuxDirection,
        side: MuxSide,
        ratio: Option<f64>,
    },
    ClosePane {
        session_id: String,
        pane_id: String,
    },
    ResizeSplit {
        session_id: String,
        direction: MuxDirection,
        before_pane_id: String,
        after_pane_id: String,
        ratio: f64,
    },
    FocusPane {
        session_id: String,
        pane_id: String,
    },
    ZoomPane {
        session_id: String,
        pane_id: String,
        zoomed: bool,
    },
    ClaimPane {
        session_id: String,
        pane_id: String,
        mode: MuxClaim,
    },
    FloatPane {
        session_id: String,
        pane_id: String,
        floating: bool,
        bounds: Option<MuxBounds>,
    },
    MoveLayer {
        session_id: String,
        layer_id: String,
        bounds: MuxBounds,
    },
    MovePane {
        session_id: String,
        pane_id: String,
        target_pane_id: String,
        direction: MuxDirection,
        side: MuxSide,
    },
    MinimizeLayer {
        session_id: String,
        layer_id: String,
        minimized: bool,
    },
    Write {
        stream_id: Uuid,
        data: String,
    },
    Resize {
        stream_id: Uuid,
        cols: u16,
        rows: u16,
    },
}
/// Where the mirrored Rex Server runs (SRV-HST-029).
#[derive(Clone, Copy, Debug, Deserialize, Serialize, JsonSchema, TS, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
#[ts(rename_all = "snake_case")]
pub enum MuxLocation {
    /// On this server's machine.
    Local,
    /// On another machine, behind the local end of an SSH forward.
    Forwarded,
}

/// Views and summaries use the terminal plugin's camelCase mux model.
#[derive(Clone, Debug, Deserialize, Serialize, JsonSchema, TS)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
#[ts(tag = "kind", rename_all = "snake_case")]
pub enum MuxValue {
    Status {
        available: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        window_moves: Option<bool>,
        /// Where the Rex Server runs, when Rex is enabled.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        location: Option<MuxLocation>,
        /// The Rex Server's host ID, once the provider has connected.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        host_id: Option<String>,
    },
    Sessions {
        #[ts(type = "unknown[]")]
        sessions: Vec<serde_json::Value>,
    },
    Session {
        #[ts(type = "unknown")]
        session: serde_json::Value,
    },
    View {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        window_moves: Option<bool>,
        #[ts(type = "unknown")]
        view: serde_json::Value,
    },
    Window {
        window_id: String,
    },
    Pane {
        pane_id: String,
    },
    Done {},
}
/// New output for several Rex panes, carried on one stream so a browser does
/// not hold one long-poll per pane (SRV-HST-029).
#[derive(Clone, Debug, Deserialize, Serialize, JsonSchema, TS)]
#[serde(deny_unknown_fields)]
pub struct MuxOutputs {
    pub outputs: Vec<MuxStreamOutput>,
}
/// One pane's output; `None` when the pane is no longer attached.
#[derive(Clone, Debug, Deserialize, Serialize, JsonSchema, TS)]
#[serde(deny_unknown_fields)]
pub struct MuxStreamOutput {
    pub stream_id: Uuid,
    pub output: Option<TerminalOutput>,
}
/// Rex view events after a cursor.
#[derive(Clone, Debug, Deserialize, Serialize, JsonSchema, TS)]
#[serde(deny_unknown_fields)]
pub struct MuxEvents {
    #[ts(type = "number")]
    pub cursor: u64,
    pub events: Vec<MuxEvent>,
    pub truncated: bool,
    pub available: bool,
}
#[derive(Clone, Debug, Deserialize, Serialize, JsonSchema, TS)]
#[serde(deny_unknown_fields)]
pub struct MuxEvent {
    pub session_id: String,
    #[ts(type = "number")]
    pub revision: u64,
    pub closed: bool,
    /// The pane whose program changed, without a layout change (SRV-HST-031).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub pane_id: Option<String>,
    /// That pane's whole new program, or `null` when the provider forgot it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional, type = "unknown")]
    pub program: Option<serde_json::Value>,
}

/// How a new Rex host gets its SSH key (SRV-HST-030).
#[derive(Clone, Debug, Deserialize, Serialize, JsonSchema, TS)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
#[ts(tag = "kind", rename_all = "snake_case")]
pub enum RexHostKey {
    /// The server generates an Ed25519 key and returns only its public key.
    Generate {},
    /// An unencrypted OpenSSH or PEM private key. It is never returned.
    Import { private_key: String },
}
/// An owner-only command on Rex hosts reached over SSH (SRV-HST-030).
#[derive(Clone, Debug, Deserialize, Serialize, JsonSchema, TS)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
#[ts(tag = "kind", rename_all = "snake_case")]
pub enum RexHostCommand {
    List {},
    Add {
        label: String,
        hostname: String,
        port: Option<u16>,
        username: String,
        /// Absolute path of the Rex socket on the host. Without it, the server
        /// runs `rex server start --json` there.
        remote_socket: Option<String>,
        key: RexHostKey,
    },
    /// Changing the target drops the trusted fingerprint and the connection.
    Update {
        host_id: Uuid,
        label: Option<String>,
        hostname: Option<String>,
        port: Option<u16>,
        username: Option<String>,
        /// An empty string clears the explicit socket.
        remote_socket: Option<String>,
    },
    /// Reads the SSH host-key fingerprint the host presents, without trusting it.
    Probe {
        host_id: Uuid,
    },
    /// Pins the fingerprint the last probe returned.
    Trust {
        host_id: Uuid,
        fingerprint: String,
    },
    /// Connects now and reports the outcome.
    Connect {
        host_id: Uuid,
    },
    /// Closes the host's mirrors and forgets its key.
    Remove {
        host_id: Uuid,
    },
}
/// Why a Rex host is not reachable. Never a path, remote output or SSH message.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, JsonSchema, TS, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
#[ts(rename_all = "snake_case")]
pub enum RexHostProblem {
    CredentialsLocked,
    HostKeyUnknown,
    HostKeyChanged,
    AuthFailed,
    Unreachable,
    RexUnavailable,
}
#[derive(Clone, Debug, Deserialize, Serialize, JsonSchema, TS)]
#[serde(deny_unknown_fields)]
pub struct RexHostStatus {
    /// A Rex provider is connected through the host.
    pub connected: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub problem: Option<RexHostProblem>,
    /// The Rex Server's host ID, once connected.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub rex_host_id: Option<String>,
}
/// A secret-free Rex host summary.
#[derive(Clone, Debug, Deserialize, Serialize, JsonSchema, TS)]
#[serde(deny_unknown_fields)]
pub struct RexHostSummary {
    pub host_id: Uuid,
    pub label: String,
    pub hostname: String,
    pub port: u16,
    pub username: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub remote_socket: Option<String>,
    /// The OpenSSH public key to add to the host's `authorized_keys`.
    pub public_key: String,
    /// The trusted SHA-256 host-key fingerprint.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub fingerprint: Option<String>,
    pub status: RexHostStatus,
}
#[derive(Clone, Debug, Deserialize, Serialize, JsonSchema, TS)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
#[ts(tag = "kind", rename_all = "snake_case")]
pub enum RexHostValue {
    Hosts {
        hosts: Vec<RexHostSummary>,
    },
    Host {
        host: RexHostSummary,
    },
    Probe {
        /// `SHA256:` fingerprint, or none with a problem.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        fingerprint: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        problem: Option<RexHostProblem>,
    },
    Done {},
}
