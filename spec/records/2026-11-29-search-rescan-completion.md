# Search rescan completion qualification

SRV-GOV-001 retains every Search cache-repair, unchanged-revision and provider
isolation assertion. No production behavior or public API changes.

Before: workflow 46221619149, Rust job 141217622071, exact feature source
`30551b56e87beb018fd0805ae119e4c8fa3afcea`, reports 159 Core unit cases passed,
one failed and one existing ignored case. The failing case is
`services::indexing::search::tests::service::unchanged_search_is_revision_stable_and_a_missing_cache_row_is_repaired`:
its deleted `Note.md` Search cache row is still absent when the helper returns.
The complete log is retained as `network-final-rust-ci-failure.log`.

The helper previously captured `passes`, selected Search and awaited any larger
counter. An in-flight pass could already have collected its Search manifest;
its later completion advanced the counter without processing the new request.
The owner already captures a requested revision before reconciliation and
publishes that revision with completion. The helper now awaits the existing
vault-level acknowledged refresh after selection, with the original ten-second
bound and no attached client. Cache-repair, metadata-hash and unchanged database
revision assertions are unchanged. No sleep, retry, quarantine or timeout
increase is introduced.

Omarchy immutable source `a68c8f04c1540e0f7b05365609f8897b6d5cde77` passes the
exact original case (one passed, zero failed) and the complete affected
`services::indexing` group (49 passed, zero failed). Strict workspace Clippy, protocol bindings and the full Rust workspace pass:
1,029 passed, zero failed and the same 12 existing opt-in ignores. The worker
then stops at specification-first because this initial source snapshot predates
the canonical documentation edits; it does not reach formatting. Final
documentation qualification uses a separate immutable snapshot without rerunning
unchanged Rust tests.

The final canonical edit initially failed mapped specification-first coverage
until the owning `server.md` was updated, then exceeded that chapter's 400-line
limit by one. Its concise acceptance paragraph now fits without changing the
limit. Final local specification and changed-document formatting checks pass.
The changed helper passes Rust 2024 formatting. An optional whole-workspace
`cargo fmt --all -- --check` also reports pre-existing formatting differences in
unmodified files; it was diagnostic only, and no unrelated file is reformatted.
Canonical source and hosted lanes remain the qualification gates.

Final documentation snapshot `c1838345c04fcf8162155bec75098302c2a46aef`
passes frozen install, protocol bindings, specification and full repository
Prettier formatting on Omarchy. Its Rust helper is byte-identical to the fully
qualified `a68c8f04` source. The final checkpoint adds only this evidence prose;
exact-head hosted checks remain required before merge.
