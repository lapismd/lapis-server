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
and data tickets MUST NOT leave the process.

### Acceptance details

- With no setting, `status` reports Rex unavailable and every other mux command fails as not found without contacting Rex, while a start that fails, hangs or reports a non-Unix endpoint, or a forwarded socket that is missing or reachable by others, reads as unavailable without its path or reason.
- A new session's `cwd` is vault-relative and resolves inside the admitted vault, a forwarded Rex rejects any `cwd` as invalid input and uses the remote user's default, and no shell program is accepted.
- Pane writes, resizes, output reads and `rename_session` or `rename_window` fail as not found for a session the client did not attach; renames use `session.set_label` and `session.set_window_label`, and an empty label restores Rex's default.
- Pane output and view events use bounded, finite, revalidated responses; one output stream carries up to 64 panes and 32 KiB per frame, and a pane the client cannot reach reads as gone.
