# Native bank sync qualification

The native sync source at `645553b5` passes all 18 focused persistence,
confinement, recovery and original-record cases and strict all-target Core
Clippy in Omarchy Docker. The complete Core suite passes 725 cases with zero
failures and ten existing ignored cases. A source snapshot taken before the
server chapter update failed its specification mapping; the final exact pushed
source passes specification, repository formatting and changed Rust formatting.
No validator was relaxed. Logs remain in `.local/beancount-sync-wide.log` and
`.local/bank-sync-spec-final.log`.

An additional composed native test at the same source executes the actual
published-algorithm Lunch Flow bundle from plugin source `a3d80c50` through
`BankModuleProvider` and the persistent `BankSyncService` with synthetic bank
responses. Repeated fetches retain exactly three stable records, including a
raw invalid record with its normalization failure; posted amount normalization,
completed receipts and cold reopen all pass. The retained log is
`.local/bank-service-composed.log`. This is native module/service composition,
not live-provider or installed-host qualification.

The native sync owner remains an unregistered Core service. Host admission,
shared credential/network composition, scheduling and reviewed editor-aware
ledger writes are still required before Bank Sync is enabled in Desktop or
hosted Server.
