# Native bank sync source ownership

The native project owner composes the admitted record capability with a
connection-scoped provider port. Connections contain only nonsecret settings
and linked ledger accounts. The module adapter checks the admitted artifact's
expected SHA-256 and constrains all guest calls to read-only Lunch Flow requests
for the selected account and opaque `api-key` slot, delegating actual network
policy and credential custody to the shared native broker supplied by the host.

Each sync persists a running receipt before provider execution. Successful
results atomically publish raw records, normalization results, source/account
identities, the proposed checkpoint and a completed receipt. Invalid raw records
remain recoverable alongside their normalization failure. Failed fetches and
malformed results retain prior records/checkpoints and categorical failure
receipts. Reopening marks running receipts interrupted without provider replay.
No method appends ledger entries, registers a renderer route or activates a
background schedule.

The exact before target is `cargo test --locked -p lapis-app-core --test
beancount_sync` in unprivileged Omarchy Docker. It fails at compilation because
the owner and provider types are absent. The after run passes three initial
cases. Expanded qualification passes five sync/recovery/adversarial cases,
three native module confinement cases and all ten original record cases, with
zero failures. Strict all-target Core Clippy also passes. The complete Core
suite and canonical checks are running before merge; logs are retained in
`.local/beancount-sync-before.log`, `.local/beancount-sync-after.log` and
`.local/beancount-sync-wide.log`.

Installed-host admission, encrypted/keychain custody composition, actual
provider transport, review and ledger acceptance, scheduling and live-bank
qualification remain independent integration gates.
