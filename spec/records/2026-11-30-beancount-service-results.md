# Bounded native service result evaluation

Native Beancount services need structured responses while reusing the existing
sandbox, broker and terminal execution budget. This source extension captures
JSON only for an explicit native-owned service call. Ordinary jobs continue to
discard their return values without attempting serialization. It registers no
bank service and grants no new authority or renderer capability.

The exact target is `cargo test --locked -p lapis-plugin-jobs --test
service_result` in unprivileged Omarchy Docker workers. The before attempt fails
once at compilation because `execute_value` does not exist. Six cases cover
sync/async output, unsupported and oversized output, unchanged legacy returns,
failed promises and terminal cancellation, bounded serialization, and absent
ambient authority. Source qualification and subsequent Bank Sync integration
remain distinct. Earlier failed attempts are retained in `.local`.

The implemented source08eb11cb passes all six exact cases with zero failures.
The before log is `.local/beancount-engine-before.log`; the after log is
`.local/beancount-engine-after.log`. Neither existing job return behavior nor
execution budgets were changed. Complete engine and strict Clippy coverage and
canonical specification checks follow before source qualification is committed.

The complete engine crate tests, strict all-target Clippy and changed Rust
formatting pass on source35c117c1. The first canonical specification pass rejects
five acceptance bullets under the existing maximum of four. The revised prose
combines the result-shape and sandbox statements without removing any condition
or changing the validator; the failed attempt remains retained.

The final remote source `65370cd5` passes all six exact cases, the complete
engine crate tests, strict all-target Clippy, Rust formatting, frozen registry
installation, canonical specification checks and repository formatting, with
zero failures. The retained log is `.local/beancount-engine-spec-qualified.log`.
This qualifies the reusable result boundary only; provider integration and
installed-host acceptance remain open in the Beancount backlog.
