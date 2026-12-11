# Workflow verification

Evidence for the Declarative workflows chapter.

<!-- prettier-ignore -->
| ID | Status | Evidence |
| --- | --- | --- |
| SRV-WFL-001 | Implemented | `Cargo.toml` has no Tauri, HTTP, renderer or terminal-service dependency; `src/lib.rs` forbids unsafe code; strict Clippy passes. |
| SRV-WFL-002 | Implemented | `tests/definition_parse.rs`: seven cases cover all trigger kinds, Bases filter queries, rejections with lines, durations, schedules and fingerprint stability. |
| SRV-WFL-003 | Implemented | `tests/engine_run.rs`: an unregistered kind fails explicitly; registering another kind leaves `command` unchanged. |
| SRV-WFL-004 | Implemented | `tests/command_executor.rs`: eight cases cover environment, vault and symlink confinement, split-secret redaction, group kill on timeout, cancel and output cap. |
| SRV-WFL-005 | Implemented | `tests/engine_run.rs`: order and cursor, first failure, retry, cancel, untrusted, unapproved and disabled skips, final states. |
| SRV-WFL-006 | Partial | Only manual execution and in-memory runs exist; triggers and durable storage are in the backlog. |
| SRV-WFL-007 | Implemented | `crates/lapis-app-protocol/tests/workflows.rs` contract tests plus `pnpm protocol:check`: bindings match Rust, unknown fields are rejected. |
| SRV-WFL-008 | Implemented | `crates/lapis-app-core/tests/workflow_service.rs`: runs outlive a detached client; closing the vault cancels the run and ends its process. |
| SRV-WFL-009 | Implemented | `workflow_service.rs`: a runtime without `WorkflowStorage` answers Unsupported to every command and spawns nothing. |
| SRV-WFL-010 | Implemented | `workflow_service.rs`: unapproved runs skip, stale fingerprint conflicts, edits withdraw approval, approvals persist outside the vault across runtimes. |
| SRV-WFL-011 | Implemented | `workflow_service.rs`: concurrency cap answers Busy, history stays within the cap, cursor pages deliver each evidence row once; `clamp_limit` unit test. |
| SRV-WFL-012 | Implemented | `crates/lapis-server/tests/workflows_http.rs`: a host without workflows answers unsupported; with `Host::with_workflows` an approved run returns `hello-from-workflow` through evidence pages and completes. `main.rs` rejects `LAPIS_SERVER_WORKFLOWS` without a data root. `web/e2e/rust-server-workflows.spec.ts` drives list, approve, run and evidence from a signed-in hosted browser session and requires a clean host shutdown. |
| SRV-WFL-013 | In progress | Specified; definition v2 parsing in `lapis-workflow-core`; Notes LN-PLUG-155–172. |
| SRV-WFL-014 | In progress | Specified; condition evaluator in `lapis-workflow-core`; Notes LN-PLUG-155–172. |
| SRV-WFL-015 | In progress | Specified; templating and shell-safe quoting in `lapis-workflow-core`; Notes LN-PLUG-155–172. |
| SRV-WFL-016 | In progress | Specified; delay executor in `lapis-workflow-core`; Notes LN-PLUG-155–172. |
| SRV-WFL-017 | In progress | Specified; webhook executor in `lapis-workflow-core`; Notes LN-PLUG-155–172. |
| SRV-WFL-018 | In progress | Specified; set-metadata executor in `lapis-workflow-core`; Notes LN-PLUG-155–172. |
| SRV-WFL-019 | In progress | Specified; own-write attribution in `lapis-workflow-core`; Notes LN-PLUG-155–172. |
