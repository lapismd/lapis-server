# Beancount authoritative record foundation

The first source slice implements only native record IO. The full production
bank service, native admission, connectors, credentials, reviewed imports,
scheduler integration and both host adapters remain in the owning backlog.
Published Studio domain algorithms are not copied into Core or the plugin.

Qualification starts with `cargo test --locked -p lapis-app-core --test
beancount_records` on Docker context `omarchy`. Eight cases cover restart and
database removal, stale/external writes, exclusive ownership, foreign identity,
path escapes, replaced physical authority, malformed/oversized records and
symlink redirection. Before/after and wider results will be retained here before
the verified source slice is committed. No real credentials or bank requests
are used. Source and consumer qualification remain distinct.

The before command runs on source834202b0 in the unprivileged Omarchy worker
`lapis-beancount-records-1796072948335`. It fails compilation once with E0432:
`lapis_app_core::beancount` does not yet exist. No runtime case is counted as
executed or passed in that baseline. The same eight-case target follows after
implementation; the failed log remains `.local/beancount-records-before.log`.

The initial implemented source19850e67 passes all eight exact cases with zero
failures in `.local/beancount-records-after.log`. Two additional schema and
record-directory replacement cases strengthen the final ten-case family.
The store uses the existing capability-confined atomic conditional writes;
no alternate ledger writer, credential store, network client or scheduler is
introduced by this foundation slice.

Source9cec2f16 passes the strengthened ten-case target and changed-file Rust
format checks. An extra repository-wide `cargo fmt --all -- --check` reports68
legacy file-format differences, reproduced unchanged on base86df0e09 in the
separate baseline control. Those files are outside this slice; canonical Rust
CI runs strict Clippy and tests, and changed Rust files pass their format check.
The optional broad-format failure remains retained for its Server owner rather
than reformatting unrelated source. The first full specification attempt stops
with one missing MCP chapter mapping for the catalog order update. This slice
adds the bank-record navigation note under that existing mapping and retains
all original specification checks.

The final focused/specification worker passes the ten-case target, changed-file
Rust formatting, frozen registry installation, complete specification checks,
App ownership, release/version checks and repository Prettier checks. Logs are
`.local/beancount-records-spec-final.log`. All validation executes in an
unprivileged, capability-dropped Omarchy Docker worker. Wider strict Clippy,
complete Core tests and Server source/catalog lanes run alongside hosted CI.
This receipt qualifies the record primitive; it does not claim those pending
wider lanes, native bank-service activation or live-provider readiness.
