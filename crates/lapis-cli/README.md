# Lapis CLI preview

Build with `cargo build -p lapis-cli --locked`, or use `cargo run --locked -p
lapis-cli -- --help`. The CLI reads and writes through a content HTTP host
that owns vault access.

```sh
lapis --target https://notes.example --token-file "$LAPIS_TOKEN_FILE" capabilities
lapis --target https://notes.example --token-file "$LAPIS_TOKEN_FILE" vault list --json
lapis --target https://notes.example --token-file "$LAPIS_TOKEN_FILE" note list --vault <UUID> --limit 25 --json
lapis --target https://notes.example --token-file "$LAPIS_TOKEN_FILE" note read --vault <UUID> --path Inbox/note.md
```

Use `--token-stdin` instead of `--token-file` to pipe a credential from its owner
or credential manager. There is no token argument. Unix token files must be
regular files owned by the effective user without group/other permissions; final
symlinks and FIFOs are refused. Other platforms currently use stdin. The host
must issue the scoped credential; owner-wide server tokens do not grant access.

Global flags may appear before or after built-in subcommands. Target, context
and credential flags precede plugin commands. For host commands, `--json` emits
one Protocol reply. Human note reads reproduce saved UTF-8 bytes exactly. Human list
output uses tab-separated columns, with next-page hints on stderr. Lists accept
`--cursor`, and note lists accept `--directory`. Vaults use UUIDs supplied by a
flag or a context.
Errors use stderr and, in JSON mode, the structured stdout reply.

The target must be an HTTPS origin, or HTTP on loopback. Redirects, environment
proxies, URL credentials/query/path suffixes and local-vault fallbacks are
disabled. `--timeout-ms` bounds a request to 1–120000 ms (default 15000).

Exit codes: 0 success; 2 invalid input; 3 unauthenticated; 4 conflict; 5 not found;
6 permission denied; 7 busy/unavailable; 8 protocol mismatch; 9 too large;
10 unsupported; 11 unknown effect. Parser syntax errors use help/stderr and 2.

For a subprocess MCP client on Unix, use:

```sh
lapis --target https://notes.example --token-file "$LAPIS_TOKEN_FILE" mcp serve --stdio
```

This connects to the host's `/mcp` endpoint. Stdin/stdout carry only MCP frames;
`--token-stdin` and `--json` are invalid in this mode. It relays the host's
tool/resource catalog and scoped reads, without a local vault runtime. The
qualified SDK is `rmcp 3.9.0`: upstream HTTP uses `2026-07-28` discovery, while
stdio clients can use that revision or `2025-11-25` initialization. Public MCP
client products and non-Unix credential custody are not yet qualified.

Upstream requests use the same explicit target rules and timeout flag, no
redirects/proxies/retries, and no response cache. Calls forward once; interactive
continuations are unsupported. There are at most 64 active forwards. Stdio input
lines are limited to 64 KiB; an oversized line is discarded and the following
request can proceed. EOF or a failed stdout closes the bridge and drains its
async services without hanging on a blocking stdin reader. Transport diagnostics
are sanitized and use stderr.

The hosted server mounts these endpoints when enabled in **Settings → Core plugins
→ Content API and MCP**. Create a scoped credential there, copy it into your
protected token file, and use the public origin shown in settings. Credentials
managed by the host may expire or be revoked. See
[SRV-SRV-010](../../spec/src/current/content.md#srv-srv-010) and the
[stdio contract](../../spec/src/current/content.md#srv-srv-012), plus the
[content backlog](../../spec/src/backlog/content-automation.md).

Compiled plugin commands use live operation discovery and the same admitted
native services as HTTP/MCP. Tasks includes 17 operations and bundled offline
Markdown help: `lapis tasks complete --help`, `lapis help tasks` and
`lapis help -k tasks`. Use `--input-file` for a JSON input object (64 KiB maximum)
and `--invocation-id` to retain an explicit lifecycle identity. See
[plugin operations](../../docs/plugin-operations.md) for scopes and recovery.

## Install the command

Official archives contain a standalone executable for macOS ARM64 and Linux
ARM64/x64. Verify the archive SHA-256 before extraction. Run `./lapis cli install`
to install a private copy at `~/.local/share/lapis/cli/lapis` and register
`~/.local/bin/lapis`. No server or credential is required for installation.
Use `--setup-path bash` or `--setup-path zsh` only if you want marked shell PATH
entries. Other shells require manual PATH setup. Open a new terminal afterward.
`lapis cli status` reports registration; `lapis cli uninstall --remove-path`
removes the owned command and unchanged marked PATH entries, retaining vaults
and credentials. Conflicting files/links are never replaced.

A private installation receipt binds the registered copy to its original source
and SHA-256. `--replace` explicitly switches between Lapis-owned sources;
unrelated or modified binaries are still refused. A missing owned registration
can be repaired by repeating installation. Setup mutations use an exclusive
per-user lock.

### Connect to an open Desktop

Enable local access in Desktop's General → Advanced settings, then create a
credential for the desired vaults, permissions and lifetime. Save its private
file outside your vault. On Unix, Desktop remembers that approved connection
locally; the CLI and MCP reuse it without a separate sign-in:

```sh
lapis vault list --json
lapis --target desktop capabilities
lapis --target desktop mcp serve --stdio
```

An MCP subprocess configuration can use command `lapis` with arguments
`["--target", "desktop", "mcp", "serve", "--stdio"]`. The command must be a
build containing Desktop discovery. An older Desktop-bundled CLI still requires
explicit `--target <origin> --token-file <file>` arguments.

Access expires or stops working after revocation, vault closure, disabling
access or Desktop restart. Recreate the credential in Desktop to reconnect.
Remote HTTPS targets require a credential for that host. Windows discovery and
durable Desktop approvals across restarts remain unqualified.

## Save and switch contexts

Save a Desktop or URL target with an optional default vault. Use `lapis vault list
--json` to find an admitted vault UUID.

```sh
lapis context set personal --target desktop --vault "$PERSONAL_VAULT_ID"
lapis context set work --target https://notes.example --vault "$WORK_VAULT_ID" \
  --token-file "$WORK_TOKEN_FILE"
lapis context use personal
lapis note read --path "Inbox/Meeting notes.md"
lapis --context work note read --path "Inbox/Meeting notes.md"
```

The active context applies to reads, writes and MCP startup. Scripts can pin a
destination with `--context NAME` or pass an explicit `--target` and `--vault`.
`--vault` overrides the selected context's default. An explicit `--target`
bypasses the saved host, vault and credential. Use one of `--target` and `--context`.
MCP tools still receive their vault UUIDs in the client request.

`context set` replaces the whole definition. `context list` marks the active
context, and `context show [NAME]` inspects a named or active context. Both support
`--json`. Use `context clear` to return to the built-in Desktop default. Clear or
switch the active context before removing it with `context remove NAME`.

Contexts are stored on Unix at `$XDG_CONFIG_HOME/lapis/contexts.json`, with
`~/.config/lapis/contexts.json` as the default. Desktop contexts reuse approved
access. URL contexts can save a protected token file path for their origin, and
an explicit `--token-file` or `--token-stdin` overrides it. Replace the contents
of the protected file when rotating the token. The token itself stays in the file.
