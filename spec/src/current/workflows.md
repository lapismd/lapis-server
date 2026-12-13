# Declarative workflows

This book owns the native workflow engine. The Notes specification owns the
definition and host contract (LN-PLUG-151–164) at
<https://lapismd.github.io/lapis-notes/>; the plugin UI is owned by
`lapis-plugin-workflows`. These requirements cover the engine crate
`lapis-workflow-core` and its application wiring in `lapis-app-core`
(SRV-WFL-020 to SRV-WFL-031; loop safety is in
[Plugin trigger loop guard](workflows-loop-guard.md), SRV-WFL-032 and SRV-WFL-033;
plugin actions are SRV-WFL-034 to SRV-WFL-040 in
[Workflow plugin actions](workflow-plugin-actions.md)). Durable run storage remains outstanding in the
[backlog](../backlog/native-services.md).

<!-- Unchanged contract for the engine crate: plugin action call extraction adds an accessor and no behavior to SRV-WFL-002; validation is `cargo test -p lapis-workflow-core --locked`. -->

## SRV-WFL-001 — Engine crate boundary

<a id="srv-wfl-001"></a>

**Requirement.** `lapis-workflow-core` MUST be a transport-independent crate that forbids unsafe code. It MUST NOT depend on Tauri, an HTTP framework, renderer code or the terminal service. Server and Desktop MUST share it.

### Acceptance details

- The manifest lists no Tauri, HTTP, renderer or terminal-service dependency.
- The crate root declares `#![forbid(unsafe_code)]`.

## SRV-WFL-002 — Definition parsing

<a id="srv-wfl-002"></a>

**Requirement.** The engine MUST parse one YAML workflow per file into a typed definition and reject invalid files with a path, line and column. Unknown keys, duplicate action ids, empty trigger or action lists and invalid durations MUST be rejected. A definition MUST yield a stable fingerprint of its action text.

### Acceptance details

- A valid file with every trigger kind parses without loss.
- Each rejection names the offending key and its position.
- Changing any command changes the fingerprint; reordering comments does not.
- A `metadata` or legacy `bases` query trigger carries a `filters` group (`and`, `or` or `not`), a `sql` query carries `sql`, and a mismatched or missing body is rejected.

## SRV-WFL-003 — Executor registry

<a id="srv-wfl-003"></a>

**Requirement.** Actions MUST run through an executor registered by kind that streams evidence, honors cancellation and returns a terminal outcome. An unregistered kind MUST fail the action explicitly. Registering another kind MUST NOT change existing kinds.

### Acceptance details

- An action naming an unregistered kind fails with an explicit message.
- Registering a second kind leaves the first kind's behavior unchanged.

## SRV-WFL-004 — Command executor

<a id="srv-wfl-004"></a>

**Requirement.** The `command` executor MUST run non-interactive processes in their own process group with a vault-confined working directory, a cleared environment plus an explicit allowlist, and a timeout. Timeout and cancellation MUST terminate the whole group. Output MUST be redacted across read boundaries and bounded per run.

### Acceptance details

- Absolute paths, parent traversal and symlink escapes outside the vault are refused before spawning.
- A secret split across two reads never appears in evidence.
- A child that outlives its shell is terminated on timeout.
- Output beyond the cap is dropped with one truncation marker.

## SRV-WFL-005 — Run lifecycle and evidence

<a id="srv-wfl-005"></a>

**Requirement.** A run MUST execute actions in order, stop at the first failed action after its retries, and finish in exactly one terminal state. Logs and step states MUST be append-only evidence with a monotonic per-run cursor. An untrusted vault or an action fingerprint that is not approved MUST skip the run without spawning anything.

### Acceptance details

- Reading evidence after a cursor returns each row once, in order.
- Cancelling a running run ends it as cancelled and runs no later action.
- A skipped run records its reason as evidence.

## SRV-WFL-006 — Triggers and durable storage

<a id="srv-wfl-006"></a>

**Requirement.** A vault with workflows enabled MUST source schedule, note and query triggers through its dispatcher and scheduler (SRV-WFL-020 to SRV-WFL-027). Durable run storage remains outstanding: run history ends with the process.

### Acceptance details

- Manual execution runs a definition once per request.
- Triggers start runs only for enabled, approved definitions and never when workflows are not enabled.
- Run history is in memory and bounded.

## SRV-WFL-007 — Protocol contract

<a id="srv-wfl-007"></a>

**Requirement.** `lapis-app-protocol` MUST define typed workflow commands and values with generated schema and TypeScript, independent of the engine crate. Commands MUST cover list, runs, run, cancel, evidence, approve and revoke. Evidence replies MUST carry the highest returned sequence as the next cursor and whether the run has finished. Requests MUST reject unknown fields.

### Acceptance details

- The schema contract and generated TypeScript include every workflow type.
- An evidence request names a run and an `after` sequence, and its page size is bounded.
- A reply's cursor, fed back as `after`, returns only later rows.

## SRV-WFL-008 — Vault-owned workflow service

<a id="srv-wfl-008"></a>

**Requirement.** Each admitted vault MUST own one workflow service that reads definitions from `.lapis/workflows/` through the vault root and runs them on the shared engine. Runs MUST outlive client detach and MUST be cancelled when the vault closes. A file that fails to parse MUST be listed with its problem and MUST NOT affect other workflows.

### Acceptance details

- Listing returns each valid workflow with its fingerprint, triggers and approval state.
- Detaching the client that started a run leaves it running.
- Closing the vault cancels running work before the vault is released.

## SRV-WFL-009 — Operator enablement

<a id="srv-wfl-009"></a>

**Requirement.** The runtime MUST execute workflows only when the host supplies workflow storage. Without it every workflow command MUST fail as unsupported and nothing MUST spawn. Hosts MUST NOT enable it by default.

### Acceptance details

- A runtime built without workflow storage answers every workflow command as unsupported.
- A command that would run something spawns nothing in that state.

## SRV-WFL-010 — Approvals outside the vault

<a id="srv-wfl-010"></a>

**Requirement.** Approvals MUST be stored in host workflow storage keyed by vault, workflow name and fingerprint, never in the vault. A changed fingerprint MUST invalidate its approval. Running MUST require a current approval and MUST NOT read approval state from synced vault files.

### Acceptance details

- Approving a fingerprint permits a run and a later edit to the command refuses it.
- Revoking removes the approval, and approvals survive a service restart.

## SRV-WFL-011 — Service bounds

<a id="srv-wfl-011"></a>

**Requirement.** An evidence page MUST NOT exceed 500 rows. Each vault MUST keep at most 200 runs, evicting the oldest finished run first and never a running one. Concurrent running runs per vault MUST be capped.

### Acceptance details

- A larger requested page is clamped to the maximum.
- Starting a run at the concurrency cap fails as busy.

## SRV-WFL-012 — Host exposure

<a id="srv-wfl-012"></a>

**Requirement.** The server MUST expose the workflow commands as one authenticated POST route per attached client and MUST enable the service only when the operator sets `LAPIS_SERVER_WORKFLOWS=1` with a data root. The route MUST apply the same client, principal and protocol checks as the terminal route. An installation without the setting MUST answer every workflow command as unsupported.

### Acceptance details

- An unauthenticated or foreign-client call is refused before a command runs.
- The setting without a data root stops startup with an explicit error.
- An approved workflow run over HTTP returns its output through evidence pages.
- Real hosted browser acceptance lists, approves, runs and reads a vault workflow through the signed-in client's route and CSRF token, then shuts the host down cleanly.

## SRV-WFL-013 — Definition v2

<a id="srv-wfl-013"></a>

**Requirement.** The parser MUST accept `note` triggers with `events`, `paths`, `tags` and `matches`, `schedule` triggers with an IANA `timezone`, and actions with `uses` and a `with` map. A `uses` kind with no registered validator MUST be rejected. `uses`, `with` and `when` MUST change the fingerprint.

### Acceptance details

- `events` accepts only `create`, `modify`, `delete` and `rename`.
- `matches` carries `filters` or `sql`, never both.
- An action with both `run` and `uses`, or neither, is rejected.
- Changing a `with` value changes the fingerprint.

## SRV-WFL-014 — Condition evaluator

<a id="srv-wfl-014"></a>

**Requirement.** The engine MUST evaluate `when` conditions with a purpose-built evaluator over `event`, `vault` and `run` data. It MUST offer comparison, boolean, `in`, `contains`, `startsWith` and `exists`, enforce step and time budgets, and read no filesystem, network, environment or secret. A false result MUST skip the run with a reason.

### Acceptance details

- An over-budget expression fails the run as skipped with a limit reason.
- Unknown identifiers and functions are errors, not false.
- All conditions in the list must hold.

## SRV-WFL-015 — Templating

<a id="srv-wfl-015"></a>

**Requirement.** `${{ expression }}` MUST expand in `with` values and webhook text. In `run` and `env` every substituted value MUST be POSIX single-quoted, and event values MUST also export as `LAPIS_EVENT_*` variables. The fingerprint MUST hash template text, not rendered text.

### Acceptance details

- A note named `a'; rm -rf ~; '.md` cannot inject a command through `run`.
- An unknown expression fails the action before execution.
- The same definition yields the same fingerprint for any event.

## SRV-WFL-016 — Delay executor

<a id="srv-wfl-016"></a>

**Requirement.** The `delay` executor MUST sleep for `with.duration` up to a one-day cap, using the shared duration syntax. Cancellation MUST end it at once as cancelled. It MUST hold no process or file handle while waiting.

### Acceptance details

- A zero, negative or over-cap duration is rejected at parse time.
- Cancelling mid-wait returns promptly with no later action run.

## SRV-WFL-017 — Webhook executor

<a id="srv-wfl-017"></a>

**Requirement.** The `webhook` executor MUST send one request to an operator-allowlisted host, follow no redirects, refuse private, loopback and link-local addresses unless allowed, cap the recorded response and redact named secrets. A non-2xx status MUST fail the action unless `expect` says otherwise.

### Acceptance details

- A host off the allowlist fails before connecting.
- A redirect response is the result, never followed.
- A resolved private address is refused after DNS resolution.
- A secret in a header never appears in evidence.

## SRV-WFL-018 — Set-metadata executor

<a id="srv-wfl-018"></a>

**Requirement.** The `set-metadata` executor MUST add, update and remove frontmatter properties through an injected note writer with the note's expected version, retrying on conflict a bounded number of times. It MUST honour `only_if_missing` and refuse paths outside the vault.

### Acceptance details

- A conflict retries against the fresh version and then succeeds or fails with the conflict.
- `only_if_missing` leaves existing properties untouched.
- A path outside the vault is refused.

## SRV-WFL-019 — Own-write attribution

<a id="srv-wfl-019"></a>

**Requirement.** A write made by a run MUST carry that run's identity, and the dispatcher MUST ignore the resulting note event unless the definition sets `include_own_writes`. Chains MUST stop at a bounded depth. Sidecar changes made by command steps are attributed by run window (SRV-WFL-032).

### Acceptance details

- A workflow that sets a property on its trigger note runs once.
- An opted-in chain stops at the depth limit and records why.

## SRV-WFL-020 — Curated SQL views and read-only query path

<a id="srv-wfl-020"></a>

**Requirement.** The application database MUST expose the views `notes`, `note_properties`, `note_tags` and `note_links`, and a read-only query method MUST accept one parsed `SELECT` or `WITH` statement over only those views. It MUST bind named parameters only, cap rows and result bytes, and enforce a wall-clock limit on a query-only connection.

### Acceptance details

- `ATTACH`, `PRAGMA`, multiple statements, writes, other tables and non-allow-listed functions are rejected by parsing, not string matching.
- Positional parameters and unbound or unsupplied named parameters are rejected.
- Results stop at 500 rows or the byte cap and say they were truncated.
- A query over the wall-clock limit returns an error and does not block other database work.

## SRV-WFL-021 — Filter compiler

<a id="srv-wfl-021"></a>

**Requirement.** Bases-shaped `and`, `or` and `not` filters MUST compile to one SQL query over the views with every value bound as a parameter. A bare formula string, an unknown column or operator, or a group beyond the depth or condition limit MUST be rejected with an error naming the cause.

### Acceptance details

- Every operator in the Notes contract compiles: comparison, `contains`, `startsWith`, `endsWith`, `isEmpty`, tag, folder, link and property operators.
- Columns under `file` resolve to the `notes` view and other names to typed properties.
- A hostile value never appears in the SQL text.

## SRV-WFL-022 — Note-event classification

<a id="srv-wfl-022"></a>

**Requirement.** The dispatcher MUST classify committed index changes into create, modify, delete and rename events against a path to content-hash baseline taken at start, so notes that already exist raise no event. It MUST skip `.lapis/` and hidden paths, debounce per trigger and path, and ignore a run's own write unless `include_own_writes` is set.

### Acceptance details

- A full-diff reset and a lagged subscriber produce the same events as incremental changes.
- Repeated changes inside the debounce window start one run, and a create followed by a delete starts none.
- A workflow that sets a property on its trigger note runs once; an opted-in chain stops at the depth limit and records why.
- The dispatcher runs only while the vault is open and workflows are enabled.

## SRV-WFL-023 — Note trigger matching and payload

<a id="srv-wfl-023"></a>

**Requirement.** A note event MUST start a run only when the trigger's events, path globs, tags, frontmatter and `matches` criteria all hold for the note. The run's event payload MUST carry `event`, `path`, `old_path`, `folder`, `name`, `tags` and `properties`, bounded in size.

### Acceptance details

- Criteria are evaluated for the event's note only, through the read-only query path.
- A delete evaluates criteria against the last indexed snapshot, kept for delete triggers that need it.
- A criteria error records a skipped run with the reason and starts no action.
- Oversized property values are replaced and the payload stays within the limit.

## SRV-WFL-024 — Schedule triggers

<a id="srv-wfl-024"></a>

**Requirement.** The scheduler MUST fire `every` and five-field `cron` triggers in the trigger's `timezone`, defaulting to the host zone, and persist each trigger's last fire time before starting the run. A restart MUST neither replay nor duplicate a fire, and occurrences missed while stopped MUST be skipped.

### Acceptance details

- Cron syntax is checked when the definition is parsed.
- Editing a trigger starts its schedule afresh.
- Daylight-saving gaps are skipped and repeated times fire once.

## SRV-WFL-025 — Query triggers

<a id="srv-wfl-025"></a>

**Requirement.** A `metadata` query trigger MUST be evaluated on its schedule and on index change. By default an item fires once when it enters the result set and again only after leaving it, while `nonempty` and `threshold` fire when their condition becomes true. Per-item state MUST persist across restarts.

### Acceptance details

- The first evaluation records existing items without firing in the default mode.
- A failing query or an unsupported query type records one skipped run and never starts an action.
- At most 20 items fire in one evaluation and the result is capped at 500 rows.

## SRV-WFL-026 — Criteria preview command

<a id="srv-wfl-026"></a>

**Requirement.** The protocol MUST provide a `criteria_preview` workflow command that validates filters or SQL and runs them read-only, returning `paths`, `total`, `truncated` and a `sample`. It MUST reject unknown fields, start no run and need no approval. It MUST fail with the typed `INDEX_REQUIRED` error while the metadata index is not open.

### Acceptance details

- Invalid criteria fail with an invalid-request error.
- A preview with no open index fails with `INDEX_REQUIRED` and a message that names the index, so a client can show guidance before retrying.
- The limit defaults to 20 and never exceeds 500.
- TypeScript bindings are generated and checked.

## SRV-WFL-027 — Executor registration and operator configuration

<a id="srv-wfl-027"></a>

**Requirement.** The vault engine MUST register the command, delay, webhook and set-metadata executors, and set-metadata MUST write through the vault's versioned frontmatter patch. Webhook policy and the default time zone MUST come from operator configuration, never from a definition.

### Acceptance details

- `LAPIS_SERVER_WORKFLOW_WEBHOOK_HOSTS` is a comma-separated allowlist; `LAPIS_SERVER_WORKFLOW_WEBHOOK_ALLOW_PRIVATE=1` permits private addresses.
- `LAPIS_SERVER_WORKFLOW_TIMEZONE`, then `TZ`, then UTC selects the default zone; an invalid explicit zone fails startup.
- Nothing starts unless `LAPIS_SERVER_WORKFLOWS` enables workflows.

## SRV-WFL-028 — Plugin trigger registration

<a id="srv-wfl-028"></a>

**Requirement.** The protocol MUST provide `register_plugin_triggers`, which replaces the vault's whole set of plugin triggers and is answered `done`, and `plugin_triggers`, which lists the accepted set (LN-PLUG-183). The engine MUST validate every declaration again, refuse any it cannot own, and persist the submitted set in host storage.

### Acceptance details

- Ids must be `namespace.name`, the namespace being the plugin id or that id without `lapis-`; a plugin may declare 16 and a vault 256.
- An id declared by two plugins is refused for both, and each plugin is named in the problem of a workflow that uses it.
- The glob must be vault-relative, end in `.json` and reach a hidden path only under `.lapis/<namespace>/`; a wildcard never matches another hidden path.
- Unknown keys, array paths without `[]` and bad payload sources are rejected; the registration survives a restart and a refused declaration never disturbs an accepted one.

## SRV-WFL-029 — Sidecar observation

<a id="srv-wfl-029"></a>

**Requirement.** An observer in the vault runtime MUST poll the files each accepted glob matches, seed every baseline silently at startup and on registration, and act on changed content only after two consecutive identical reads. It MUST evaluate the declaration's closed rule over parsed JSON and never run plugin code.

### Acceptance details

- `array-item-added` raises per new key, `array-item-removed` per removed key using the previous item, and `field-changed` per key in both whose field differs; a missing field reads as null and `from` and `to` are optional.
- Items without a scalar key and duplicate keys are skipped and recorded as trigger errors; one change raises at most 20 occurrences.
- A created file is compared with an empty baseline; a deleted file removes each prior item; a file reappearing under another name with identical content is a move and raises nothing.
- Unparseable JSON or an oversized file records one trigger error per content and keeps the baseline; a write attributed to a workflow's own run is ignored by that workflow unless `include_own_writes` is set, and a chained write runs one level deeper.

## SRV-WFL-030 — Plugin trigger payload and runs

<a id="srv-wfl-030"></a>

**Requirement.** Each occurrence MUST build a typed `event.payload` by copying values from `$item`, `$doc` and `$file`, coercing them to the declared type and cutting strings at 2,048 bytes. An absent or mistyped value MUST drop the occurrence and record a trigger error; removals read `$item` and `$doc` from the previous document.

### Acceptance details

- Payload text is data: `${{ }}`, quotes and shell syntax reach a command only as one quoted literal.
- A trigger's `where` condition runs over `event`; a false or failing condition records a skipped run with its reason.
- `$file.name` is the file's base name including its extension.
- Trigger errors are recorded as skipped runs of each enabled workflow that names the trigger and kept, bounded, for inspection.

## SRV-WFL-031 — Plugin triggers and actions in definitions

<a id="srv-wfl-031"></a>

**Requirement.** A definition MAY list `on: - plugin: { trigger, where?, include_own_writes? }` and a step `uses: plugin-action` with `with: { action, optional input }`, or the equivalent step-level `plugin-action` map. An unknown or refused trigger or plugin action MUST be a definition problem that stops the workflow from being approved, listed as valid or run.

### Acceptance details

- A plugin action is known only when it was registered and resolved as [Workflow plugin actions](workflow-plugin-actions.md) requires; an unregistered host reports it as unknown rather than skipping or failing it late.
- The action id, input templates and step exclusivity with `run` and `uses` are checked when the file is parsed.
- Trigger text is not executable text; action and input text is part of the approved fingerprint.
