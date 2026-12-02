# Admitted native bank service

Requirements: SRV-BEAN-004 through SRV-BEAN-007; SRV-PSVC-001 through
SRV-PSVC-003. Source owner: lapis-app-core. No host route is activated here.

## Behavior and review

The native registry composes the installed Beancount module, real vault/project
record store and sync owner with the shared network authority and host credential
callback. No request selects a module, transport, digest or custody namespace.
Trust, safe mode, installation version/fingerprint, enablement and ledger
capability gate operations. Provider admission is checked before execution and
after normalization before publishing records or advancing checkpoints.

Credentials use native-derived vault/plugin/project/source scope in existing
host custody. Status, replacement and deletion expose only a configured boolean.
Connection, transaction and operation pages bind to the record content version
and generic JSON budget; oversized items fail without modifying stored bytes.
Observer closure fences replies without replaying or cancelling accepted sync.

## Evidence

Product commands execute in the remote Omarchy Docker context with the existing
Server CI image and an immutable JJ source snapshot. No local product test or
user profile is used.

- Exact target: `cargo test --locked -p lapis-app-core --test service_beancount`.
- Before implementation: target failed to compile because the service was absent.
- Initial implementation: one pass, one failure due to treating the scheduled-job
  enabled flag as native trust. Removed that incorrect gate; two passed.
- Expanded tests: seven passed; adding cold-reopen and oversized tests exposed a
  missing mutable fixture binding at compile time. Corrected the test binding.
- Final focused run: nine passed, zero failed. Covers source/project/vault
  credential isolation through one custody backend, deletion, absent credentials,
  project escape, guest transport input, changed module, safe mode, disabled and
  revoked installation, mid-call revocation, version-bound pagination, oversized
  observations, repeated-sync deduplication, cold reopen and observer closure.
- Full Core, strict Clippy, protocol, format and specification checks pending.

## Remaining acceptance

This is native source qualification using synthetic provider responses, not live
bank qualification. Server authenticated HTTP, Desktop Tauri/OS custody, Studio
consumption, background scheduling and reviewed editor-aware ledger imports
remain independently qualified in the owning backlog. Existing connector
algorithms and shared scheduler are reused at those boundaries.
