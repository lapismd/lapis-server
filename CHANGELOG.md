# @lapismd/lapis-server

## 2.21.0

### Minor Changes

- [#247](https://github.com/lapismd/lapis-server/pull/247) [`e0f2042`](https://github.com/lapismd/lapis-server/commit/e0f204254115728ee34b80c25824a8a4278e940d) Thanks [@stevejuma](https://github.com/stevejuma)! - Run workflow plugin actions against the server's native operations. Plugins register actions with `register_plugin_actions`; a `plugin-action` step renders its input as typed data, calls the resolved operation as an internal engine principal with a per-run grant, and records evidence without input values. The approval fingerprint now covers each action's operation, version and effect. Steps can read earlier results as `steps.<id>.output`, and `run.started_at` and `run.local_date` are available to templates and conditions.

## 2.20.0

### Minor Changes

- [#242](https://github.com/lapismd/lapis-server/pull/242) [`55b6f53`](https://github.com/lapismd/lapis-server/commit/55b6f537b6774d2e981a8e70342c6e70ee17aba6) Thanks [@stevejuma](https://github.com/stevejuma)! - Support moving running Rex tabs within and between attached sessions.

### Patch Changes

- [#248](https://github.com/lapismd/lapis-server/pull/248) [`1ecd794`](https://github.com/lapismd/lapis-server/commit/1ecd79417108f206b5ab86cb1e5039e4f7629fd6) Thanks [@stevejuma](https://github.com/stevejuma)! - Bound plugin trigger loops: a sidecar change first seen while a file-writing workflow run is in flight, or shortly after, is attributed to that run, so a command step that writes its own trigger's sidecar no longer re-fires its workflow unless `include_own_writes` is set (then the chain stops at the depth limit). Each workflow and plugin trigger is also limited to 20 starts per minute, recorded as one skipped run.

## 2.19.0

### Minor Changes

- [#241](https://github.com/lapismd/lapis-server/pull/241) [`032f2db`](https://github.com/lapismd/lapis-server/commit/032f2dba6b48eb549ba8c63c6b1b6481af20137c) Thanks [@stevejuma](https://github.com/stevejuma)! - Workflows can start from plugin-contributed declarative triggers. A host
  registers trigger declarations with `register_plugin_triggers`; the engine
  validates them, watches their sidecar JSON files and raises typed occurrences for
  `on: - plugin: { trigger, where? }`. `plugin-action` steps (`uses: plugin-action` or step-level) are accepted in
  definitions but reported as unknown, because the server runs no plugin actions.

### Patch Changes

- [#238](https://github.com/lapismd/lapis-server/pull/238) [`8b11f9d`](https://github.com/lapismd/lapis-server/commit/8b11f9d80000c021ee4eea5c27b610385aff428e) Thanks [@stevejuma](https://github.com/stevejuma)! - The Rex multiplexer service and owner-added Rex hosts now live in `lapis-app-core`'s public `services::rex` module, so desktop Lapis can mirror Rex without copying the server's implementation. The hosted server's Rex settings, routes and behaviour are unchanged.

- [#240](https://github.com/lapismd/lapis-server/pull/240) [`2329b0b`](https://github.com/lapismd/lapis-server/commit/2329b0bf6e50372817e58b6953fbcc2b42e31b1c) Thanks [@stevejuma](https://github.com/stevejuma)! - `lapis-app-core` now resolves a host's terminal launch policy for every new shell rather than once per client, through the new `Runtime::with_terminal_launch`, whose refusal fails only that launch. Native hosts such as desktop Lapis can re-read a user's shell setting each time. The hosted server's Bash profile and terminal behaviour are unchanged.

## 2.18.0

### Minor Changes

- [#230](https://github.com/lapismd/lapis-server/pull/230) [`18ee746`](https://github.com/lapismd/lapis-server/commit/18ee7468f7a78a2d56b0ce50f07dce1cfd97d15c) Thanks [@stevejuma](https://github.com/stevejuma)! - Workflows now start from note events, schedules and metadata queries. A vault-owned dispatcher classifies index changes into create, modify, delete and rename events, ignores a run's own writes, and evaluates `matches` criteria through new read-only `notes`, `note_properties`, `note_tags` and `note_links` SQL views. The delay, webhook and set-metadata executors are registered, and a `criteria_preview` command previews filters or SQL. Operators configure webhooks with `LAPIS_SERVER_WORKFLOW_WEBHOOK_HOSTS` and `LAPIS_SERVER_WORKFLOW_WEBHOOK_ALLOW_PRIVATE`, and the default cron zone with `LAPIS_SERVER_WORKFLOW_TIMEZONE`.

## 2.17.0

### Minor Changes

- [#233](https://github.com/lapismd/lapis-server/pull/233) [`7dcfb23`](https://github.com/lapismd/lapis-server/commit/7dcfb23f753afb2f037fac2c8a73c7dd320cf98d) Thanks [@stevejuma](https://github.com/stevejuma)! - The hosted Terminal shows the application each Rex terminal runs, such as Claude Code, Codex, Neovim or zsh, on its pane and window tab. A live indicator shows when a program reports, through OSC 7501, that it is working, waiting for permission, a question or sign-in, done, or failed. The session menu shows which sessions need attention. Terminal 0.7.0 draws these from the program facts the server now passes through from Rex.

## 2.16.0

### Minor Changes

- [#216](https://github.com/lapismd/lapis-server/pull/216) [`208bb7c`](https://github.com/lapismd/lapis-server/commit/208bb7c9117b5a30108bf94e5f9825368b5047a9) Thanks [@stevejuma](https://github.com/stevejuma)! - The hosted Terminal passes a Rex `TerminalMuxClient` to the plugin when the server enables Rex mirroring, so Rex sessions can be attached, split, resized and typed into from the browser.

- [#219](https://github.com/lapismd/lapis-server/pull/219) [`84d6796`](https://github.com/lapismd/lapis-server/commit/84d6796685d909988e8d4515a2bf4761a595b085) Thanks [@stevejuma](https://github.com/stevejuma)! - The hosted Terminal can mirror a Rex Server on another machine through the local end of an operator-run SSH forward, set with `LAPIS_SERVER_REX_FORWARDED_SOCKET`. The forwarded socket must be private to the server's user, never falls back to a local Rex, and takes no vault `cwd`. Mux `status` now reports `location` and, once connected, the Rex `host_id`.

- [#220](https://github.com/lapismd/lapis-server/pull/220) [`db456bf`](https://github.com/lapismd/lapis-server/commit/db456bf0de44665b6ace7ea5870bf183b5262267) Thanks [@stevejuma](https://github.com/stevejuma)! - The owner can add Rex hosts that the server reaches over SSH through `terminal/rex-hosts`. Host records and private keys live only in encrypted credential custody; the embedded client pins a probed host key, discovers the remote Rex socket with `rex server start --json`, and bridges it to a private local socket. Mux, output and event routes accept an optional `host` query, and problems are fixed codes.

- [#211](https://github.com/lapismd/lapis-server/pull/211) [`35aba8a`](https://github.com/lapismd/lapis-server/commit/35aba8a7394c4070e2e32ca5b1e755837d75403e) Thanks [@stevejuma](https://github.com/stevejuma)! - Add optional Rex multiplexer mirroring for the hosted Terminal. Setting `LAPIS_SERVER_REX_SOCKET` to an absolute Rex Server socket path enables client-scoped mux commands at `/api/v3/clients/{client}/terminal/mux`, Rex pane output and view-event streams. Rex is off by default, runs as the server's OS user and is offered only under the single-user model.

- [#218](https://github.com/lapismd/lapis-server/pull/218) [`634fcc6`](https://github.com/lapismd/lapis-server/commit/634fcc6b8d716bdff41e5357897ef86c1e5f35b7) Thanks [@stevejuma](https://github.com/stevejuma)! - The hosted Terminal can rename Rex sessions and windows: the mux client gains `renameSession` and `renameWindow`, carried by new `rename_session` and `rename_window` mux commands.

- [#214](https://github.com/lapismd/lapis-server/pull/214) [`4307511`](https://github.com/lapismd/lapis-server/commit/43075116761f149a8e2dcc4a29291aee79bfdb1a) Thanks [@stevejuma](https://github.com/stevejuma)! - Add the optional `rex` Mod with the hash-pinned Rex Server Linux release, and `LAPIS_SERVER_REX_COMMAND`, which starts Rex as the server user on first use and connects to the socket it reports.

### Patch Changes

- [#217](https://github.com/lapismd/lapis-server/pull/217) [`610e42e`](https://github.com/lapismd/lapis-server/commit/610e42eb4134460229429569436f58d617ce72ff) Thanks [@stevejuma](https://github.com/stevejuma)! - Carry every Rex pane on one output stream so typing in mirrored panes no longer waits for a free browser connection.

- [#228](https://github.com/lapismd/lapis-server/pull/228) [`2969e18`](https://github.com/lapismd/lapis-server/commit/2969e18b5b69e8a8f28c46667d02a85f0d448ccb) Thanks [@stevejuma](https://github.com/stevejuma)! - The hosted Terminal draws a Rex pane at the grid Rex holds for it as soon as the pane opens, so panes sized by Rex.app or another client no longer render at 80x24 with garbled prompts. Terminal 0.6.1 also takes control of a pane when it is focused so it fits and rewraps to the Lapis pane.

- [#225](https://github.com/lapismd/lapis-server/pull/225) [`d589a63`](https://github.com/lapismd/lapis-server/commit/d589a63cdd3e819b92a7ff4ab15fb249167dec9f) Thanks [@stevejuma](https://github.com/stevejuma)! - The workflow engine crate gains note criteria, timezone schedules, conditions, `${{ }}` templating with shell-safe quoting, and delay, webhook and set-metadata executors. They are not wired into the server yet, so workflows still run manually.

## 2.15.0

### Minor Changes

- [#205](https://github.com/lapismd/lapis-server/pull/205) [`ca6aee4`](https://github.com/lapismd/lapis-server/commit/ca6aee4094d31894ada67574140b99370aea723d) Thanks [@stevejuma](https://github.com/stevejuma)! - Admit the native workflows port in the hosted web client. The notes session passes `client.workflows` to `@lapis-notes/app-profile` so the Workflows plugin can list, run, cancel, approve and read evidence over `POST /api/v3/clients/{client}/workflows`, and the first-party Lapis packages move to `@lapis-notes/api` 0.10 and `@lapis-notes/app-profile` 0.4.

- [#206](https://github.com/lapismd/lapis-server/pull/206) [`59ab913`](https://github.com/lapismd/lapis-server/commit/59ab9132d42f43fa33a504b494b86c8270076edd) Thanks [@stevejuma](https://github.com/stevejuma)! - Add a Server-run OAuth host for plugins. With the browser authentication profile, a credential key and a confidential Google web client (`LAPIS_SERVER_GOOGLE_OAUTH_CLIENT_ID` plus `LAPIS_SERVER_GOOGLE_OAUTH_CLIENT_SECRET_FILE`), admitted plugins (`LAPIS_SERVER_OAUTH_PLUGINS`, default `contacts`) can link Google accounts through `/plugin-oauth/callback`. Tokens are sealed in the control database and only attached to fenced People API requests made through `/api/v3/clients/{client}/plugin-oauth`.

## 2.14.0

### Minor Changes

- [#202](https://github.com/lapismd/lapis-server/pull/202) [`0dcc8cc`](https://github.com/lapismd/lapis-server/commit/0dcc8cc2da84eec54ec6e4b6fb0e34ebdc43b365) Thanks [@stevejuma](https://github.com/stevejuma)! - Add declarative vault workflows. `lapis-workflow-core` parses `.lapis/workflows/` definitions and runs approved command actions with confinement, timeout, cancellation and secret redaction. The server exposes `POST /api/v3/clients/{client}/workflows` and enables it only when the operator sets `LAPIS_SERVER_WORKFLOWS=1` with a data root.

## 2.13.0

### Minor Changes

- [#196](https://github.com/lapismd/lapis-server/pull/196) [`218b31b`](https://github.com/lapismd/lapis-server/commit/218b31b3192f3b0841756f9bb4ae939a2aad8646) Thanks [@stevejuma](https://github.com/stevejuma)! - Admit bounded read-only operations from enabled signed vault plugin archives with a vault-specific authorization snapshot.

### Patch Changes

- [#193](https://github.com/lapismd/lapis-server/pull/193) [`621d2d8`](https://github.com/lapismd/lapis-server/commit/621d2d85bde23b940defc85b6a8a9f419e6d6996) Thanks [@stevejuma](https://github.com/stevejuma)! - Resolve the selected vault before discovering CLI plugin commands and help.

## 2.12.2

### Patch Changes

- [#191](https://github.com/lapismd/lapis-server/pull/191) [`bb0ddc7`](https://github.com/lapismd/lapis-server/commit/bb0ddc733b22786dffbe78135671bbb04682a06c) Thanks [@stevejuma](https://github.com/stevejuma)! - Release native database owner locks explicitly after teardown so cold vault and cache reopens do not remain busy because of inherited subprocess descriptors.

## 2.12.1

### Patch Changes

- [#184](https://github.com/lapismd/lapis-server/pull/184) [`f1b605f`](https://github.com/lapismd/lapis-server/commit/f1b605fe15ac196ebea1f503cf317ee9816754e6) Thanks [@stevejuma](https://github.com/stevejuma)! - Expose installation-approved native plugin services to hosted workspaces through the public SDK and the admitted attachment lifetime.

- [#185](https://github.com/lapismd/lapis-server/pull/185) [`04e2888`](https://github.com/lapismd/lapis-server/commit/04e28884c5a0b38676b3e42ff84832f4577a8669) Thanks [@stevejuma](https://github.com/stevejuma)! - Persist bounded bank connection names, rules and account presentation with native configuration. Replace the configured source list atomically using its observed version while retaining removed-source history.

## 2.12.0

### Minor Changes

- [#179](https://github.com/lapismd/lapis-server/pull/179) [`064ab3b`](https://github.com/lapismd/lapis-server/commit/064ab3b97c2c865dec815c9bd41cc1efc9f97629) Thanks [@stevejuma](https://github.com/stevejuma)! - Save named Lapis CLI contexts for Desktop and remote hosts. Switch the active
  host and default vault with `lapis context use` or select one for a single command
  with `--context`. Remote contexts can remember a protected token file path.

### Patch Changes

- [#178](https://github.com/lapismd/lapis-server/pull/178) [`daa6dad`](https://github.com/lapismd/lapis-server/commit/daa6dad4a44faac86fc58d07a59a1f2a541800bf) Thanks [@stevejuma](https://github.com/stevejuma)! - Add native Beancount service registration with installed-module admission,
  shared vault/project/source credential custody, guarded provider execution,
  durable sync and bounded version-bound observations. Host activation remains
  separately qualified.

- [#170](https://github.com/lapismd/lapis-server/pull/170) [`14eec2d`](https://github.com/lapismd/lapis-server/commit/14eec2db7487983082ff23a2fc8df060e2307893) Thanks [@stevejuma](https://github.com/stevejuma)! - Add capability-scoped, durable vault-local Beancount record storage for native
  bank-service integration, with atomic conditional writes, exclusive ownership
  and physical-root validation. Provider services and host activation remain
  separate from this storage foundation.

- [#177](https://github.com/lapismd/lapis-server/pull/177) [`63402d8`](https://github.com/lapismd/lapis-server/commit/63402d8dbff98c195b985b5de81a865a83b3fded) Thanks [@stevejuma](https://github.com/stevejuma)! - Add native-only plugin service registration, bounded protocol messages and
  attachment-scoped observer leases. Native grants independently admit handlers;
  counted work survives observer retirement while late replies are fenced.
  Bank handler registration and host activation remain separate integration work.

- [#182](https://github.com/lapismd/lapis-server/pull/182) [`6a11bc3`](https://github.com/lapismd/lapis-server/commit/6a11bc3f1903352e2f88ae90cfc662424ff7768f) Thanks [@stevejuma](https://github.com/stevejuma)! - Recognize installed optional native service declarations for Beancount while
  retaining explicit native plugin grants and vault/module admission.

- [#181](https://github.com/lapismd/lapis-server/pull/181) [`57cd6ad`](https://github.com/lapismd/lapis-server/commit/57cd6ad25378644ee45cd8efe4e87abf1c48503f) Thanks [@stevejuma](https://github.com/stevejuma)! - Keep native chat available with an empty operator agent catalogue so opening AI windows and conversation history no longer produces repeated “Native turns are not selected” errors. Sending remains unavailable until an operator declares an agent target.

- [#180](https://github.com/lapismd/lapis-server/pull/180) [`57feab8`](https://github.com/lapismd/lapis-server/commit/57feab86266581200a2449f5a5fb4ab3e263b1bc) Thanks [@stevejuma](https://github.com/stevejuma)! - Expose installation-approved native plugin services through authenticated,
  attachment-scoped Server HTTP transport. Beancount registration is opt-in and
  uses existing encrypted host custody, with no-store observations and native
  lease, trust and message-boundary checks.

## 2.11.0

### Minor Changes

- [#159](https://github.com/lapismd/lapis-server/pull/159) [`c215ab6`](https://github.com/lapismd/lapis-server/commit/c215ab6df10bd5f4572dc905532b5cddee462fcc) Thanks [@stevejuma](https://github.com/stevejuma)! - Allow explicitly approved background jobs to make bounded native HTTP requests
  with opaque, vault/plugin/job-scoped credential bindings. Cancel requests on
  policy changes and require inspection before replaying uncertain external effects.

### Patch Changes

- [#162](https://github.com/lapismd/lapis-server/pull/162) [`8706f9e`](https://github.com/lapismd/lapis-server/commit/8706f9eac5f7905f841f3d4bceb02d6ae45d14e0) Thanks [@stevejuma](https://github.com/stevejuma)! - Retain tab-scoped editing ownership through authentication reload so an ordinary
  browser can retire verified clean claims after server session revocation. Keep
  dirty claims protected and durable tracking under explicit offline consent.

## 2.10.0

### Minor Changes

- [#153](https://github.com/lapismd/lapis-server/pull/153) [`321c0f3`](https://github.com/lapismd/lapis-server/commit/321c0f3cf445fb76af1d3c31550081cd672f23a5) Thanks [@stevejuma](https://github.com/stevejuma)! - Use one encrypted Server credential store for Repository, forge accounts, and approved plugins. Supply the installation key via `LAPIS_SERVER_CREDENTIAL_KEY` or `LAPIS_SERVER_CREDENTIAL_KEY_FILE`, which replace the repository-only setting. Operators can approve trusted plugin IDs with `LAPIS_SERVER_CREDENTIAL_PLUGINS`.

- [#152](https://github.com/lapismd/lapis-server/pull/152) [`6f9fa94`](https://github.com/lapismd/lapis-server/commit/6f9fa94d0f134ca55d315390940fc906ed5f2bb2) Thanks [@stevejuma](https://github.com/stevejuma)! - Add opt-in native plugin background jobs with bounded headless execution, durable scheduling, scoped vault operations, persistent notifications and explicit runner handoff.

### Patch Changes

- [#151](https://github.com/lapismd/lapis-server/pull/151) [`498c114`](https://github.com/lapismd/lapis-server/commit/498c114abcbbc04486d6d486ce3cec9083f74874) Thanks [@stevejuma](https://github.com/stevejuma)! - Expose checked vault operations to Android and iOS hosts through the shared Rust core.

- [#157](https://github.com/lapismd/lapis-server/pull/157) [`758084f`](https://github.com/lapismd/lapis-server/commit/758084f3c6c9f0d97ba3191e5c79df1f02c75bc1) Thanks [@stevejuma](https://github.com/stevejuma)! - Expose native plugin background-job controls through the authenticated hosted vault attachment, with real installed-plugin detach and cold-restart acceptance.

## 2.9.2

### Patch Changes

- [#149](https://github.com/lapismd/lapis-server/pull/149) [`cadc20b`](https://github.com/lapismd/lapis-server/commit/cadc20b8200e3388486549509a00981b6c164eb6) Thanks [@stevejuma](https://github.com/stevejuma)! - Synchronize the CLI executable version with the Server release and reject mismatched CLI archives before building for Homebrew distribution.

## 2.9.1

### Patch Changes

- [#147](https://github.com/lapismd/lapis-server/pull/147) [`b69ca71`](https://github.com/lapismd/lapis-server/commit/b69ca710f2140c5ac906fc8ce5f3e10f1aa7261c) Thanks [@stevejuma](https://github.com/stevejuma)! - Reuse approved local Desktop access for CLI commands and stdio MCP without a separate sign-in. Validate private discovery records and preserve explicit remote credentials, offline help and protocol-only MCP output.

## 2.9.0

### Minor Changes

- [#145](https://github.com/lapismd/lapis-server/pull/145) [`489c275`](https://github.com/lapismd/lapis-server/commit/489c275ae7563e81122965a40b256407d455f2e0) Thanks [@stevejuma](https://github.com/stevejuma)! - Add scoped keyword, semantic and hybrid note search, plus version-guarded
  frontmatter reads and patches, across MCP, the Content API and the CLI.

## 2.8.1

### Patch Changes

- [#143](https://github.com/lapismd/lapis-server/pull/143) [`914b5bd`](https://github.com/lapismd/lapis-server/commit/914b5bd2b01ebb0899010582e0e70fbe597b58cb) Thanks [@stevejuma](https://github.com/stevejuma)! - Show the sign-in screen automatically when a hosted browser session expires.

## 2.8.0

### Minor Changes

- [#137](https://github.com/lapismd/lapis-server/pull/137) [`00361d2`](https://github.com/lapismd/lapis-server/commit/00361d2d10c54e4850c7217619a2dbfe147efe25) Thanks [@stevejuma](https://github.com/stevejuma)! - Provide inline Notes and Tasks views to external MCP Apps clients. Read notes with the Lapis Markdown preview, edit task scheduling and Inbox properties, and complete tasks through scoped native Tasks operations.

## 2.7.3

### Patch Changes

- [#138](https://github.com/lapismd/lapis-server/pull/138) [`6d5010d`](https://github.com/lapismd/lapis-server/commit/6d5010de7e5e33c3ac9458eb9c4cb4d843a04578) Thanks [@stevejuma](https://github.com/stevejuma)! - Advertise registered operation scopes in the MCP OAuth challenge so clients can request note, skill, and task access during sign-in. Owners choose which optional scopes to grant.
  MCP capabilities now report the same credential-scoped operations as the tool list.

## 2.7.2

### Patch Changes

- [#135](https://github.com/lapismd/lapis-server/pull/135) [`8e532f6`](https://github.com/lapismd/lapis-server/commit/8e532f6211e93f91b7b638a12f768f3b05137af7) Thanks [@stevejuma](https://github.com/stevejuma)! - Adopt the shared Lapis browser presentation contract for hosted PWA appearance,
  theme colour, install identity, and window-controls geometry.

## 2.7.1

### Patch Changes

- [#133](https://github.com/lapismd/lapis-server/pull/133) [`56ec300`](https://github.com/lapismd/lapis-server/commit/56ec300e6cab11944f8a583d85eb6f60e1dc0ce9) Thanks [@stevejuma](https://github.com/stevejuma)! - Add Markdown note creation and conditional replacement to MCP, the Content API operation catalog, and the Lapis CLI. Owners can grant `notes:write` for selected vaults through OAuth consent or Content API and MCP settings.

## 2.7.0

### Minor Changes

- [#130](https://github.com/lapismd/lapis-server/pull/130) [`4a18273`](https://github.com/lapismd/lapis-server/commit/4a18273359c94cb223ba914e816e7a9b3e43fd1c) Thanks [@stevejuma](https://github.com/stevejuma)! - Make Lapis Server installable, keep recent Markdown notes and drafts available offline on trusted devices, and restore the live vault after reconnecting.

### Patch Changes

- [#131](https://github.com/lapismd/lapis-server/pull/131) [`d24955c`](https://github.com/lapismd/lapis-server/commit/d24955cd6abbd2c27ca428587c5ca0d7797483b3) Thanks [@stevejuma](https://github.com/stevejuma)! - Update MCP consent and credential settings with a shared searchable vault picker, add permission search to consent, advertise registered plugin scopes in MCP resource discovery, and publish the Lapis logo for connecting clients.

- [#130](https://github.com/lapismd/lapis-server/pull/130) [`4a18273`](https://github.com/lapismd/lapis-server/commit/4a18273359c94cb223ba914e816e7a9b3e43fd1c) Thanks [@stevejuma](https://github.com/stevejuma)! - Show hosted connection state in the status bar with recovery details on demand.

## 2.6.1

### Patch Changes

- [#128](https://github.com/lapismd/lapis-server/pull/128) [`773e480`](https://github.com/lapismd/lapis-server/commit/773e480232aaa8cf83b1af08396ae06903b552f2) Thanks [@stevejuma](https://github.com/stevejuma)! - Bring the vault-style Account & security page to the hosted app, with account and passkey action menus, a Server API documentation link, and stable navigation back to vault management.

## 2.6.0

### Minor Changes

- [#121](https://github.com/lapismd/lapis-server/pull/121) [`0dcfe84`](https://github.com/lapismd/lapis-server/commit/0dcfe84f76746dd9be25aa765fea7ae7197b0e43) Thanks [@stevejuma](https://github.com/stevejuma)! - Add persistent scoped personal access tokens, owner passkeys, MCP OAuth connections, and generated OpenAPI documentation with an authenticated Swagger UI.

### Patch Changes

- [#124](https://github.com/lapismd/lapis-server/pull/124) [`14a8e61`](https://github.com/lapismd/lapis-server/commit/14a8e618bf61d238f6e4da351bf4b6b102168e91) Thanks [@stevejuma](https://github.com/stevejuma)! - Display the complete Content API and MCP addresses in wider, copyable settings fields.

- [#126](https://github.com/lapismd/lapis-server/pull/126) [`bb085bf`](https://github.com/lapismd/lapis-server/commit/bb085bfd2a867c32a6e5689f50cd358d8d436741) Thanks [@stevejuma](https://github.com/stevejuma)! - Group integration settings, separate personal and temporary credential forms, and add icons to both sign-in buttons.

## 2.5.2

### Patch Changes

- [#115](https://github.com/lapismd/lapis-server/pull/115) [`d8556bb`](https://github.com/lapismd/lapis-server/commit/d8556bb1fc13052f4e35005eb5851d34d31a7732) Thanks [@stevejuma](https://github.com/stevejuma)! - Apply the reviewed coloured Bash prompt and listings to real Server terminals, abbreviate the managed vault UUID in the prompt, and preserve startup hooks, full paths and a server opt-out.

## 2.5.1

### Patch Changes

- [#111](https://github.com/lapismd/lapis-server/pull/111) [`f37c08a`](https://github.com/lapismd/lapis-server/commit/f37c08a1c63fb34f908b47b9acde4ab5b3b06b30) Thanks [@stevejuma](https://github.com/stevejuma)! - Use JetBrains Mono for hosted Terminal views and add review scenarios for terminal themes, reloads, and multiple sessions.

## 2.5.0

### Minor Changes

- [#108](https://github.com/lapismd/lapis-server/pull/108) [`92643b3`](https://github.com/lapismd/lapis-server/commit/92643b3a10503109f4647a0c3c37ebf6306356d2) Thanks [@stevejuma](https://github.com/stevejuma)! - Include Terminal in the default hosted workspace, backed by the native PTY service and the released first-party Terminal UI.

## 2.4.0

### Minor Changes

- [#62](https://github.com/lapismd/lapis-server/pull/62) [`1170e99`](https://github.com/lapismd/lapis-server/commit/1170e99c5ba13a1c9a14c1782456be698a16dc49) Thanks [@stevejuma](https://github.com/stevejuma)! - Expose scoped skill list/install/update commands, native package discovery and durable protection of locally edited skills. Keep stdin credentials available across operation discovery and invocation.

### Patch Changes

- [#96](https://github.com/lapismd/lapis-server/pull/96) [`83add62`](https://github.com/lapismd/lapis-server/commit/83add62b95b4e1f7274da9608ef658916f01f517) Thanks [@stevejuma](https://github.com/stevejuma)! - Patch HTTP tooling dependencies and refresh Mermaid math rendering to the supported release with patched KaTeX.

## 2.3.0

### Minor Changes

- [#93](https://github.com/lapismd/lapis-server/pull/93) [`da8f541`](https://github.com/lapismd/lapis-server/commit/da8f541cfe530221bb492e16b936a442f7ad04ff) Thanks [@stevejuma](https://github.com/stevejuma)! - Expose shared Repository History remotes and credentials settings, targeted log
  and footer actions, and passive native backup synchronization with explicit
  recovery. Consume released framework and History packages; keep credential
  custody and accepted operations in the native host.

## 2.2.0

### Minor Changes

- [#68](https://github.com/lapismd/lapis-server/pull/68) [`861c348`](https://github.com/lapismd/lapis-server/commit/861c348f4bf62636e50ed3e1ae4173d19d2e9d3e) Thanks [@stevejuma](https://github.com/stevejuma)! - Bundle the Lapis CLI, provide safe per-user registration and removal, and expose versioned CLI downloads in General → Advanced settings.

- [#71](https://github.com/lapismd/lapis-server/pull/71) [`3a9d06e`](https://github.com/lapismd/lapis-server/commit/3a9d06ed3bc89f8586e06121113438030d4c9277) Thanks [@stevejuma](https://github.com/stevejuma)! - Add the first disabled-by-default Lapis Sync native foundation: guarded encrypted objects, an opaque operation journal, dependency-ordered signed-event storage with conditional per-device HEAD discovery, stable bounded arrival catch-up with immutable membership history, and durable S256 account consent with revocable discovery credentials.

### Patch Changes

- [#82](https://github.com/lapismd/lapis-server/pull/82) [`43abcc4`](https://github.com/lapismd/lapis-server/commit/43abcc4926e1f405bacdd343519f68ae4f9ebcbb) Thanks [@stevejuma](https://github.com/stevejuma)! - Keep immutable vault history readable during native ancestral-head publication by consuming the qualified owning JJ Store repair.

- [#79](https://github.com/lapismd/lapis-server/pull/79) [`f963abe`](https://github.com/lapismd/lapis-server/commit/f963abe0f5ffb2b32730895378a80ae2d79bbfb4) Thanks [@lapismd-dependency-bot](https://github.com/apps/lapismd-dependency-bot)! - Refresh first-party Lapis dependencies to the published versions recorded in this pull request.

- [#85](https://github.com/lapismd/lapis-server/pull/85) [`7bb15e4`](https://github.com/lapismd/lapis-server/commit/7bb15e45d3f590f0f92111efbbe1f5228f231e0a) Thanks [@stevejuma](https://github.com/stevejuma)! - Add explicitly selected scoped native Sync account custody with exclusive ownership and inspect-before-retry recovery for uncertain protected writes.

- [#84](https://github.com/lapismd/lapis-server/pull/84) [`5ed5769`](https://github.com/lapismd/lapis-server/commit/5ed5769ec9607b23f95b5aef42f31efe88f3eed3) Thanks [@stevejuma](https://github.com/stevejuma)! - Add bounded native Sync account transport and proof-bound inspection and cancellation of uncertain discovery-credential handoffs, preserving outcomes through consent-request cleanup and restart.

- [#86](https://github.com/lapismd/lapis-server/pull/86) [`907e647`](https://github.com/lapismd/lapis-server/commit/907e647283a0e3981a2c5aa31e43cde9a92732f1) Thanks [@stevejuma](https://github.com/stevejuma)! - Coordinate protected native Sync account connection, restore and sign-out with persisted intent and inspect-before-retry recovery for uncertain network or custody outcomes.

- [#78](https://github.com/lapismd/lapis-server/pull/78) [`0de44fc`](https://github.com/lapismd/lapis-server/commit/0de44fc67974b5f09ac12e7e4d315d108993e749) Thanks [@stevejuma](https://github.com/stevejuma)! - Add an explicit browser consent screen for native Sync account connections, preserving sign-in, request inspection and uncertain decision outcomes.

- [#77](https://github.com/lapismd/lapis-server/pull/77) [`4739af2`](https://github.com/lapismd/lapis-server/commit/4739af2cf38ef5e7e8fc7665894928e69967ea0a) Thanks [@stevejuma](https://github.com/stevejuma)! - Add bounded S256 account handoff, owner consent inspection, managed-vault discovery and discovery-credential sign-out.

## 2.1.0

### Minor Changes

- [#60](https://github.com/lapismd/lapis-server/pull/60) [`5ac69ff`](https://github.com/lapismd/lapis-server/commit/5ac69ff7633fcce41d2b1b98dc84c7d6dd6970df) Thanks [@stevejuma](https://github.com/stevejuma)! - Add scoped native plugin operations across HTTP, MCP and CLI, beginning with Tasks reads, guarded actions and lifecycle recovery. Include shared command schemas, authored offline help and cold declaration recovery.

## 2.0.3

### Patch Changes

- [#57](https://github.com/lapismd/lapis-server/pull/57) [`c187d15`](https://github.com/lapismd/lapis-server/commit/c187d1533431f2fb73eac7601dd1df51f26e4212) Thanks [@lapismd-dependency-bot](https://github.com/apps/lapismd-dependency-bot)! - Refresh first-party Lapis dependencies to the published versions recorded in this pull request.

## 2.0.2

### Patch Changes

- [#54](https://github.com/lapismd/lapis-server/pull/54) [`bf1960c`](https://github.com/lapismd/lapis-server/commit/bf1960cc211d59f6bb82a63ef609f973736b9eb6) Thanks [@lapismd-dependency-bot](https://github.com/apps/lapismd-dependency-bot)! - Refresh first-party Lapis dependencies to the published versions recorded in this pull request.

- [#53](https://github.com/lapismd/lapis-server/pull/53) [`a94a84c`](https://github.com/lapismd/lapis-server/commit/a94a84cfd86e1544eb8a1dcb85eb9a0c67f02c4d) Thanks [@lapismd-dependency-bot](https://github.com/apps/lapismd-dependency-bot)! - Refresh first-party Lapis dependencies to the published versions recorded in this pull request.

## 2.0.1

### Patch Changes

- [#50](https://github.com/lapismd/lapis-server/pull/50) [`315cf0c`](https://github.com/lapismd/lapis-server/commit/315cf0c6ebf6fd131b3fe58fdd879e860bdf4ba5) Thanks [@lapismd-dependency-bot](https://github.com/apps/lapismd-dependency-bot)! - Refresh first-party Lapis dependencies to the published versions recorded in this pull request.

- [#52](https://github.com/lapismd/lapis-server/pull/52) [`97cad87`](https://github.com/lapismd/lapis-server/commit/97cad8782abb61afc9ef2b6608c644cb07bc3181) Thanks [@lapismd-dependency-bot](https://github.com/apps/lapismd-dependency-bot)! - Refresh first-party Lapis dependencies to the published versions recorded in this pull request.

## 2.0.0

### Major Changes

- [#45](https://github.com/lapismd/lapis-server/pull/45) [`089e4c8`](https://github.com/lapismd/lapis-server/commit/089e4c887f723812ed074309e79d4ad3625ea8bf) Thanks [@stevejuma](https://github.com/stevejuma)! - Make the default Docker image Homebrew-free and include checksum-verified JJ 0.45.1. Install agent CLIs through OCI Mods. Normal and -slim tags now share the minimal image; remove legacy Homebrew package environment settings when upgrading. Existing data and old Homebrew volumes are preserved.

### Minor Changes

- [#47](https://github.com/lapismd/lapis-server/pull/47) [`3aae069`](https://github.com/lapismd/lapis-server/commit/3aae0697efeacae8adb3a446bfa3986d469157a2) Thanks [@stevejuma](https://github.com/stevejuma)! - Observe hosted vault file changes through an authenticated native event stream with bounded replay and recovery, replacing recursive browser filesystem polling while preserving user-file updates and application-owned configuration handling.

### Patch Changes

- [#48](https://github.com/lapismd/lapis-server/pull/48) [`542133f`](https://github.com/lapismd/lapis-server/commit/542133ffa4adb9c1f65a0c26330393c4e0cd70c3) Thanks [@stevejuma](https://github.com/stevejuma)! - Restore the last successfully opened vault after an authenticated browser reload,
  with fresh admission, owner-scoped browser preferences and safe chooser recovery.

## 1.1.0

### Minor Changes

- [#38](https://github.com/lapismd/lapis-server/pull/38) [`78354bb`](https://github.com/lapismd/lapis-server/commit/78354bb8197115ba83e621fab4be35bc5a6f6422) Thanks [@stevejuma](https://github.com/stevejuma)! - Add a reusable static OCI Mod loader and optional per-agent Mod images for Codex, Cursor, Claude Code and OpenCode. Publish a smaller server image alongside the existing Homebrew image, with digest-verified runtime extensions, safe file publication, ordered initialization hooks, independent caching and preserved application startup and signals.

- [#35](https://github.com/lapismd/lapis-server/pull/35) [`e55e7af`](https://github.com/lapismd/lapis-server/commit/e55e7afc2bf32528c737a6ddb660154ad67b67ad) Thanks [@stevejuma](https://github.com/stevejuma)! - Add authenticated, client-owned native terminals with bounded output streams and ordered cleanup, backed by the Deno-free Terminal Host engine.

### Patch Changes

- [#36](https://github.com/lapismd/lapis-server/pull/36) [`f7ca048`](https://github.com/lapismd/lapis-server/commit/f7ca048e743dc34d2a185d35d704a2f037d6f3a6) Thanks [@stevejuma](https://github.com/stevejuma)! - Place Content API and MCP settings under Core plugins and document the same
  navigation location for the pending Desktop integration.

- [#42](https://github.com/lapismd/lapis-server/pull/42) [`43d6657`](https://github.com/lapismd/lapis-server/commit/43d66573cb278f7e89c8c3e013e2e629c19f9810) Thanks [@lapismd-dependency-bot](https://github.com/apps/lapismd-dependency-bot)! - Refresh first-party Lapis dependencies to the published versions recorded in this pull request.

- [#39](https://github.com/lapismd/lapis-server/pull/39) [`530a6c4`](https://github.com/lapismd/lapis-server/commit/530a6c425e9183f93ee74c0b16bb4111fdc838f0) Thanks [@stevejuma](https://github.com/stevejuma)! - Adopt the repaired jj-store command lease so completed backup sessions and
  relink operations cannot leave the next native command spuriously busy.

- [#41](https://github.com/lapismd/lapis-server/pull/41) [`7563116`](https://github.com/lapismd/lapis-server/commit/75631165c25a0b6cb5e464d93c8314a471ef5160) Thanks [@stevejuma](https://github.com/stevejuma)! - Adopt released History 0.2.4 to avoid persistent notification clears during healthy status polling.

- [#40](https://github.com/lapismd/lapis-server/pull/40) [`0d04a69`](https://github.com/lapismd/lapis-server/commit/0d04a690ab61a91f8dfa84101fbde29eec47b5ab) Thanks [@stevejuma](https://github.com/stevejuma)! - Consume the released Notes API, Workspace, UI and File Explorer packages that exclude plugin runtime assets from vault indexing and serialize plugin installations through progress operations. Add cold registry-consumer request-budget acceptance to renderer CI.

- [#35](https://github.com/lapismd/lapis-server/pull/35) [`e55e7af`](https://github.com/lapismd/lapis-server/commit/e55e7afc2bf32528c737a6ddb660154ad67b67ad) Thanks [@stevejuma](https://github.com/stevejuma)! - Add a checkout-built root Docker Compose demo with sample environment, generated bootstrap credentials, and a local-context startup script.

## 1.0.2

### Patch Changes

- [#16](https://github.com/lapismd/lapis-server/pull/16) [`fd92fb5`](https://github.com/lapismd/lapis-server/commit/fd92fb521f9ac49a20bb97293c32f50c5e31cbaa) Thanks [@stevejuma](https://github.com/stevejuma)! - Extend the opt-in debug backup diagnostics across shutdown and final capture
  with fixed safe categories while preserving public errors and backup behavior.

- [#28](https://github.com/lapismd/lapis-server/pull/28) [`7dadbfc`](https://github.com/lapismd/lapis-server/commit/7dadbfcf7859fd639cdbf1526f8879c759a36b2f) Thanks [@stevejuma](https://github.com/stevejuma)! - Add shared native content-access controls for host settings: disabled startup,
  named read-only credentials, scope/expiry status, disable/re-enable with fenced
  drain and vault retirement. Production endpoints and plugin screens remain pending.

- [#24](https://github.com/lapismd/lapis-server/pull/24) [`19727d3`](https://github.com/lapismd/lapis-server/commit/19727d3f539142f3dcd643899973138ffeceea48) Thanks [@stevejuma](https://github.com/stevejuma)! - Add an initial lapis CLI client for capabilities, admitted vault/note lists and
  note reads, with protected credential input, JSON output and stable exit codes.
  Production host mounting, writes, MCP and CLI distribution remain pending.

- [#27](https://github.com/lapismd/lapis-server/pull/27) [`c8345f0`](https://github.com/lapismd/lapis-server/commit/c8345f00bdbcbe0b0c9408ae2188b8ca0d68db64) Thanks [@stevejuma](https://github.com/stevejuma)! - Add a source CLI MCP stdio bridge to the shared host endpoint, with protected
  credential files, current and legacy stdio negotiation, bounded requests and
  safe shutdown. Production host mounts and plugin settings remain pending.

- [#19](https://github.com/lapismd/lapis-server/pull/19) [`aa2940c`](https://github.com/lapismd/lapis-server/commit/aa2940c2811fbf59d530ac5116cb04a16444ce49) Thanks [@stevejuma](https://github.com/stevejuma)! - Add portable content automation contracts for shared Server, Desktop, CLI and
  MCP integration, with strict input validation and generated protocol drift
  checks. This foundation does not enable new endpoints or external access.

- [#22](https://github.com/lapismd/lapis-server/pull/22) [`b9ac7ae`](https://github.com/lapismd/lapis-server/commit/b9ac7ae685d1bf3509ddc1d1653bbfd32635b603) Thanks [@stevejuma](https://github.com/stevejuma)! - Add a shared read-only content HTTP adapter with scoped credentials, strict
  origin/input checks, bounded native admission and direct UTF-8 note responses.
  Production Server/Desktop mounting and CLI/MCP integration remain pending.

- [#26](https://github.com/lapismd/lapis-server/pull/26) [`b1260ea`](https://github.com/lapismd/lapis-server/commit/b1260eac2e570dd00f817ef2c44c7c449a960db4) Thanks [@stevejuma](https://github.com/stevejuma)! - Add a shared read-only MCP adapter with official SDK interoperability, scoped
  tools and note resources, and shared HTTP admission for Server/Desktop hosts.
  Production mounting, OAuth, writes and the CLI stdio bridge remain pending.

- [#20](https://github.com/lapismd/lapis-server/pull/20) [`afdbe8c`](https://github.com/lapismd/lapis-server/commit/afdbe8cee7930c475806f478ae378096d9c233bc) Thanks [@stevejuma](https://github.com/stevejuma)! - Add shared read-only native content sessions with vault admission, revocation,
  expiry, bounded reads and snapshot-bound pagination. External endpoints and
  content writes remain disabled pending their own integration slices.

- [#22](https://github.com/lapismd/lapis-server/pull/22) [`1836958`](https://github.com/lapismd/lapis-server/commit/1836958fe39dffb237ad7a3f0378c3da45ae4028) Thanks [@stevejuma](https://github.com/stevejuma)! - Add shared ephemeral read-only content test credentials with bounded admission,
  redacted secrets, scoped dispatch, expiry cleanup and revocation/shutdown drain.
  Host endpoints, persistent grants and external consent remain pending.

- [#31](https://github.com/lapismd/lapis-server/pull/31) [`38910a1`](https://github.com/lapismd/lapis-server/commit/38910a1e505a7d6bb02457ec06a8b04a4830bd2d) Thanks [@stevejuma](https://github.com/stevejuma)! - Add optional read-only content API and MCP endpoints to the hosted server, with plugin settings for scoped expiring credentials, revocation and disablement. Persist the enable preference while keeping credentials process-local and out of browser settings storage.

- [#25](https://github.com/lapismd/lapis-server/pull/25) [`9ecdcbc`](https://github.com/lapismd/lapis-server/commit/9ecdcbca6be91b30cfa749adb8a8ff15c4840dc0) Thanks [@lapismd-dependency-bot](https://github.com/apps/lapismd-dependency-bot)! - Refresh first-party Lapis dependencies to the published versions recorded in this pull request.

- [#13](https://github.com/lapismd/lapis-server/pull/13) [`c8dd72a`](https://github.com/lapismd/lapis-server/commit/c8dd72a302edfd100b1be03669ec49ff60ba698e) Thanks [@lapismd-dependency-bot](https://github.com/apps/lapismd-dependency-bot)! - Adopt Design Core 0.12.2 and align the published Notes application cohort with
  the dependency ranges verified by the coordinated Notes source update.

- [#14](https://github.com/lapismd/lapis-server/pull/14) [`73c7709`](https://github.com/lapismd/lapis-server/commit/73c7709eb36cfed6f286635a3fe726fb916b0a10) Thanks [@stevejuma](https://github.com/stevejuma)! - Publish multi-architecture server images and align the hosted login inputs with
  Design Core's neutral form chrome.

- [#32](https://github.com/lapismd/lapis-server/pull/32) [`92e1be4`](https://github.com/lapismd/lapis-server/commit/92e1be4eabf0962f95eb8e1ca5d55ffaa4a19380) Thanks [@stevejuma](https://github.com/stevejuma)! - Allow GitHub Pages deployment timeout handling and one bounded retry, and finish
  active deployments before deploying newer Storybook builds.

- [#17](https://github.com/lapismd/lapis-server/pull/17) [`8fcadb9`](https://github.com/lapismd/lapis-server/commit/8fcadb984effd5aafb0c03cf8ea0445648bdc37c) Thanks [@stevejuma](https://github.com/stevejuma)! - Include persistent Homebrew-backed Codex, Cursor, Claude Code and OpenCode
  tooling in the server image, with bottle-only operator package installation.

- [#13](https://github.com/lapismd/lapis-server/pull/13) [`3de2f98`](https://github.com/lapismd/lapis-server/commit/3de2f981b17f4832fd48ac266ba8c6c6f4ca5e4c) Thanks [@lapismd-dependency-bot](https://github.com/apps/lapismd-dependency-bot)! - Serialize ARM64 Homebrew bottle downloads and prime the tooling layer before
  multi-architecture image publication.

- [#18](https://github.com/lapismd/lapis-server/pull/18) [`774dcc7`](https://github.com/lapismd/lapis-server/commit/774dcc72ee8f641e4c65d08ac55719ebe41f6767) Thanks [@stevejuma](https://github.com/stevejuma)! - Cross-compile the ARM64 server and build static Web assets on the native build
  platform so multi-architecture image publication completes within its deadline.

## 1.0.1

### Patch Changes

- [#9](https://github.com/lapismd/lapis-server/pull/9) [`4150cac`](https://github.com/lapismd/lapis-server/commit/4150cac6f2fef28b128421e4e3a851b848acdcf3) Thanks [@stevejuma](https://github.com/stevejuma)! - Restore the retained native Markdown, Search, Tasks and Docs projection engines
  through pinned owning Git dependencies in default App Core builds. Explicit
  vault ownership and write admission remain unchanged.

- [#11](https://github.com/lapismd/lapis-server/pull/11) [`912fe10`](https://github.com/lapismd/lapis-server/commit/912fe1000d8af14bceeb99ab06ef4a2ed5ca1a22) Thanks [@stevejuma](https://github.com/stevejuma)! - Restore the branded Deno login and vault chooser, full-height shared Notes
  workspace session, production Storybook coverage and current Lapis dependencies.

## 1.0.0

### Major Changes

- Publish the hosted server image `ghcr.io/lapismd/lapis-server`. A push to main tags the image with the 7-character commit hash, and a `v*` tag publishes that release.
