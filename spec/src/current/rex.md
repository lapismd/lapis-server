# Rex multiplexer mirroring

The hosted Terminal can mirror sessions from a local Rex Server, a terminal
multiplexer, through Terminal Host's `lapis-terminal-rex` provider. The plugin
renders Rex windows and split layouts; Rex stays the source of truth for layout.
The optional `rex` [Mod](mods.md) (`ghcr.io/lapismd/mods:rex-<version>`) installs
the hash-pinned Rex Linux release as `/usr/local/bin/rex`.
The hosted web client passes a `TerminalMuxClient` to the Terminal plugin over the
mux routes. Pane I/O reuses the plugin's session client keyed by stream;
closing a pane or the plugin stops output and detaches without closing Rex panes.

## SRV-HST-029 — Rex multiplexer mirroring

<a id="srv-hst-029"></a>

**Requirement.** Rex mirroring MUST be off unless the operator sets
`LAPIS_SERVER_REX_SOCKET` to an absolute Unix socket path or
`LAPIS_SERVER_REX_COMMAND` to an absolute `rex` executable. With a command, the
server MUST run `rex server start --json` as its own user, bounded in time, only
when no configured socket accepts a connection, and MUST connect to the
configured socket or else the reported Unix endpoint. Rex runs as the
server's OS user, so it MUST be offered only under this single-user model
([SRV-HST-003](hosted.md#srv-hst-003)). Mux commands, pane output and view events MUST
authenticate the owning vault client in the same way as
[SRV-HST-020](hosted.md#srv-hst-020). The server MUST hold one
`lapis-terminal-rex` provider for the process and connect it on first use.
It MUST track which client attached each Rex session. A session MUST stay
mirrored while any client holds it, and a client MUST reach only panes of
sessions it attached. Detach, expiry, logout and shutdown MUST release that
client's sessions without closing Rex windows or blocks. Rex reconnect tokens
and data tickets MUST NOT leave the process.

### Acceptance details

- With neither setting, `status` reports Rex unavailable, and every other mux command fails as not found without contacting Rex; a start that fails, hangs or reports a non-Unix endpoint is rejected.
- A new session's `cwd` is vault-relative and resolves inside the admitted vault, and no shell program is accepted.
- Pane writes, resizes, output reads and `rename_session` or `rename_window` fail as not found for a session the client did not attach; renames use `session.set_label` and `session.set_window_label`, and an empty label restores Rex's default.
- Pane output and view events use bounded, finite, revalidated responses; one output stream carries up to 64 panes and 32 KiB per frame, and a pane the client cannot reach reads as gone.
