# Rex multiplexer mirroring

The hosted Terminal can mirror sessions from a local Rex Server, a terminal
multiplexer, through Terminal Host's `lapis-terminal-rex` provider. The plugin
renders Rex windows and split layouts; Rex stays the source of truth for layout.

## SRV-HST-029 — Rex multiplexer mirroring

<a id="srv-hst-029"></a>

**Requirement.** Rex mirroring MUST be off unless the operator sets
`LAPIS_SERVER_REX_SOCKET` to an absolute Unix socket path. Rex runs as the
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

- With no socket configured, `status` reports Rex unavailable, and every other mux command fails as not found without contacting Rex.
- A new session's `cwd` is vault-relative and resolves inside the admitted vault, and no shell program is accepted.
- Pane writes, resizes and output reads fail as not found for a stream whose session the client did not attach.
- Pane output and view events use bounded, finite, revalidated responses, as for native terminal output.
