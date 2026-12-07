# Declarative workflows

This book owns the native workflow engine. The Notes specification owns the
definition and host contract (LN-PLUG-151–164) at
<https://lapismd.github.io/lapis-notes/>; the plugin UI is owned by
`lapis-plugin-workflows`. These requirements cover the engine crate
`lapis-workflow-core`. Scheduling, note and query triggers, durable storage and
the application protocol remain outstanding in the [backlog](../backlog/native-services.md).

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
- A `bases` query trigger carries a Bases `filters` group (`and`, `or` or `not`), and a query without it, or a filter on another query type, is rejected.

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

**Requirement.** The engine MUST add schedule, note and query triggers, conditions and durable run storage through this specification before they ship. Until then, only manual execution is available and run history ends with the process.

### Acceptance details

- No schedule, note or query trigger starts a run in this crate.
- Manual execution runs a definition once per request.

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
