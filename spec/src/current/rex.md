# Rex multiplexer mirroring

The hosted Terminal can mirror sessions from a Rex Server, a terminal
multiplexer, through Terminal Host's `lapis-terminal-rex` provider. The Rex
Server runs on this machine, or on another machine behind the local end of an
operator-run SSH forward. The plugin
renders Rex windows and split layouts; Rex stays the source of truth for layout.
The optional `rex` [Mod](mods.md) (`ghcr.io/lapismd/mods:rex-<version>`) installs
the hash-pinned Rex Linux release as `/usr/local/bin/rex`.
The hosted web client passes a `TerminalMuxClient` to the Terminal plugin over the
mux routes. Pane I/O reuses the plugin's session client keyed by stream;
closing a pane or the plugin stops output and detaches without closing Rex panes.

## Shared Rex service

`lapis-app-core` owns the transport-neutral Rex service in its public
`services::rex` module: explicit connection values, the lazy provider,
per-client session holds and stream admission, mux command dispatch, pane
output, view events, release and shutdown, and owner-added SSH hosts with
their bridge. Hosts pick the client identity, resolve a new session's `cwd`
inside the vault they admitted, and lend a credential custody scope for Rex
hosts. The server only admits vault clients, reads its operator settings,
binds custody to the `RexHosts` namespace, and serves the HTTP routes.
Desktop Lapis consumes the same module instead of copying it. The mux wire
types stay in `lapis-app-protocol`'s `terminal` module.

## Rex on another machine

The server never runs `ssh`, opens TCP to Rex, or holds Rex tokens outside the
process. The operator runs and supervises the forward (a systemd unit,
`autossh`, or a launchd agent) as the server's own OS user:

```sh
ssh -N -o ExitOnForwardFailure=yes -o StreamLocalBindUnlink=yes \
    -o ServerAliveInterval=15 \
    -L /run/lapis/rex/rex.sock:/run/user/1000/rex/server.sock user@host
```

Then set `LAPIS_SERVER_REX_FORWARDED_SOCKET=/run/lapis/rex/rex.sock`. The
remote path is the remote user's Rex socket:
`$XDG_RUNTIME_DIR/rex/server.sock` on Linux, or
`~/Library/Application Support/rex/server.sock` on macOS. OpenSSH creates the
local socket with mode 0600. Its directory must belong to the server's user
(or root) and must not be writable by others. SSH authenticates the hop; on the
remote machine, Rex sees the remote `sshd` acting as the remote user. A
forwarded Rex therefore gives the server's single owner the full rights of the
remote account.

Panes are "remote" relative to the Rex Server, not to this machine. Panes on
the forwarded machine stream; panes Rex runs on a third machine stay
placeholders.

## Rex hosts the owner adds

The server's own Rex stays operator-configured. The owner can also add Rex
hosts from the hosted Terminal. The server reaches each one over SSH with a key
held in credential custody, so the owner signs in once. A host is an SSH
target (`user@hostname:port`), a key the server generated or the owner
imported, and a pinned SSH host-key fingerprint. For each connected host the
server listens on a Unix socket in a private directory of its own, and carries
each connection on that socket to the remote Rex socket over an SSH
`direct-streamlocal@openssh.com` channel. This is what `ssh -L` does, kept
inside the process. The provider reaches that socket as it reaches a forwarded
Rex.

## SRV-HST-030 — Owner-added Rex hosts

<a id="srv-hst-030"></a>

**Requirement.** The owner MAY add at most 16 Rex hosts through the
authenticated `terminal/rex-hosts` route, which inherits the owner admission
of [SRV-HST-020](hosted.md#srv-hst-020). Host records and private keys MUST be
held only in the encrypted credential store
([SRV-SRV-015](server.md#srv-srv-015)) under the reserved `RexHosts`
namespace, bound to the owner. When custody is absent or locked, host commands
MUST fail as unavailable, and no host record MAY be written anywhere else.
Responses MUST NOT carry a private key. A generated key MUST be Ed25519, and
only its OpenSSH public key MAY be returned. An imported key MUST be an
unencrypted OpenSSH or PEM private key, and it MUST be checked before it is
stored.

The server MUST connect to a host only after the owner has trusted its SSH
host-key fingerprint. `probe` reports the SHA-256 fingerprint the host
presents, and `trust` MUST pin exactly the last probed value. A presented key
that differs from the pinned one MUST refuse the connection until the owner
trusts again. The server MUST use an embedded SSH client: it MUST NOT run
`ssh`, write a key to a file, or accept a host key on its own. Without an
explicit remote socket, the server MUST run `rex server start --json` on the
host, bounded in time, and use the reported absolute `unix://` endpoint. The
local end of each bridge MUST be a mode-0600 socket in a private directory
owned by the server's user, reached through the forwarded connector with the
owner-only policy. The server MUST NOT open TCP to Rex, and MUST NOT fall back
to another host or to the server's own Rex.

Mux commands, pane output and view events MUST take an optional `host` query
parameter. Without it, they address the server's own Rex
([SRV-HST-029](#srv-hst-029)). With it, they address that host's own provider,
with the same client holds, scoping and release rules, and with no `cwd`.
Updating a host's target, or removing a host, MUST close its mirrors and drop
its connection. Removing a host MUST also forget its key. Failures MUST be
reported as fixed problem codes (`credentials_locked`, `host_key_unknown`,
`host_key_changed`, `auth_failed`, `unreachable`, `rex_unavailable`), never as
paths, remote output or SSH messages. A host gives the single owner the full
rights of the remote account, so hosts MUST be offered only under
[SRV-HST-003](hosted.md#srv-hst-003).

### Acceptance details

- Adding, listing, updating and removing a host round-trips through custody, survives a restart, never returns a private key, and fails as unavailable when custody is locked.
- An untrusted host and a changed host key refuse to connect with `host_key_unknown` and `host_key_changed`; a rejected key reads as `auth_failed`; `trust` refuses a fingerprint that was not probed.
- Against an embedded test SSH server, a trusted host discovers the remote socket with `rex server start --json`, mirrors a fake Rex session, and streams a pane, all addressed with `host`.
- Mux commands with an unknown `host` fail as not found, mux commands, output and events without `host` address the server's own Rex so existing clients are unchanged, and removing a host closes its mirrors.

## SRV-HST-029 — Rex multiplexer mirroring

<a id="srv-hst-029"></a>

**Requirement.** Rex mirroring MUST be off unless the operator sets
`LAPIS_SERVER_REX_SOCKET` to an absolute Unix socket path,
`LAPIS_SERVER_REX_COMMAND` to an absolute `rex` executable, or
`LAPIS_SERVER_REX_FORWARDED_SOCKET` to the absolute local end of an SSH
forward to a Rex Server on another machine. The forwarded setting MUST NOT be
combined with either other setting, and startup MUST fail when it is. A
forwarded Rex MUST be reached through `lapis-terminal-rex`'s forwarded
connector, which refuses a socket or directory that other users can reach.
The server MUST NOT run `ssh` itself, start a local Rex, or fall back to
a local socket for it. When Rex is enabled, `status` MUST report its
`location`, `local` or `forwarded`, without contacting Rex, and the Rex
`host_id` once the provider has connected. A forwarded Rex MUST NOT accept a
`cwd`, because a vault path names this machine. With a command, the
server MUST run `rex server start --json` as its own user, bounded in time, only
when no configured socket accepts a connection, and MUST connect to the
configured socket or else the reported Unix endpoint. Rex runs as the
server's OS user, or as the forwarded machine's account, so it MUST be offered
only under this single-user model
([SRV-HST-003](hosted.md#srv-hst-003)). Mux commands, pane output and view events MUST
authenticate the owning vault client in the same way as
[SRV-HST-020](hosted.md#srv-hst-020). The server MUST hold one
`lapis-terminal-rex` provider for the process and connect it on first use.
It MUST track which client attached each Rex session. A session MUST stay
mirrored while any client holds it, and a client MUST reach only panes of
sessions it attached. Detach, expiry, logout and shutdown MUST release that
client's sessions without closing Rex windows or blocks. Rex reconnect tokens
and data tickets MUST NOT leave the process. Each mirrored pane MUST report the
grid Rex holds for its block as soon as its stream opens, so the hosted
Terminal draws a pane another client sizes at that grid rather than its own
default. The mirror, holds and admission MUST be implemented once, in
`lapis-app-core`'s public `services::rex` module, which MUST accept explicit
connection values as well as these settings and MUST NOT read the
environment or resolve a vault path itself.

### Acceptance details

- With no setting, `status` reports Rex unavailable and every other mux command fails as not found without contacting Rex, while a start that fails, hangs or reports a non-Unix endpoint, or a forwarded socket that is missing or reachable by others, reads as unavailable without its path or reason; explicit connection values refuse relative paths, and the server settings map to the same values.
- A new session's `cwd` is vault-relative and resolves inside the admitted vault, a forwarded Rex rejects any `cwd` as invalid input and uses the remote user's default, and no shell program is accepted.
- Pane writes, resizes, output reads and `rename_session` or `rename_window` fail as not found for a session the client did not attach; renames use `session.set_label` and `session.set_window_label`, and an empty label restores Rex's default.
- Pane output and view events use bounded, finite, revalidated responses; one output stream carries up to 64 panes and 32 KiB per frame, and a pane the client cannot reach reads as gone.

## SRV-HST-031 — Terminal programs and status

<a id="srv-hst-031"></a>

**Requirement.** The server MUST pass through, unchanged, each mirrored
terminal's `program` that `lapis-terminal-rex` reports. That covers its
foreground process, ancestors, title, OSC 7501 status records and exit, in the
attach and view responses and in session summaries. A view event that names a
`pane_id` MUST carry that pane's whole new `program`, or `null` when the
provider forgot it, and MUST reach only clients that hold its session, like
every other view event ([SRV-HST-029](#srv-hst-029)). The hosted web client
MUST forward `paneId` and `program` to the Terminal plugin. The server MUST NOT
inspect processes, parse terminal output, poll Rex, install agent hooks or
change agent configuration. Rex is the only source of these facts.

### Acceptance details

- A Rex that lacks the `process` or `program_status` method still mirrors; its panes report the program unsupported instead of failing attach.
- Program events carry no layout revision change, so clients never refetch or remount a renderer for them.
- Rex Server 1.0.1 reports process and OSC 7501 status, and no coding agent is known to emit OSC 7501 by itself.
- Status appears only when an agent or a hook the user installed on the Rex host reports it, while the application icon still follows the foreground process; desktop Lapis has no Rex provider and reports no programs.

## Window moves

Status omits `window_moves` until Rex connects. Attach and view report the negotiated capability, which requires Rex revision 22. A caller must hold both sessions on the same host. Using the source session as the destination reorders the window. A transfer preserves its running panes and assigns new stream IDs in the destination.
