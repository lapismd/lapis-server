# Native bank dispatch source qualification

Requirements: SRV-BEAN-004 through SRV-BEAN-007. Source: PR178,
`daa6dad4a44faac86fc58d07a59a1f2a541800bf`. The preceding implementation
receipt retains the original failures and focused test inventory.

On Omarchy, the immutable implementation snapshot completed the exact nine-case
service target and the full Core suite: 740 passed, zero failed, ten existing
ignored cases. Strict all-target Core Clippy passed with warnings denied. The
only differences between that tested snapshot and the pushed head are canonical
specification, evidence and release-note text. Final-head frozen install,
protocol, specification, ownership and Prettier checks all passed remotely.

An additional whole-workspace Rust format check failed on existing baseline
format drift plus the new native-services module ordering. Repeating it at
`9be69fd3` reproduced the unrelated baseline drift. The module order is corrected
in the separate host-adoption follow-up; no assertions, limits or required
checks are waived. Whole-workspace format cleanup belongs to its own follow-up.

This qualifies native dispatch, scope isolation, policy fences, durable sync,
retired-observer completion and bounded paging with synthetic provider results.
It does not qualify HTTP/Tauri presentation, scheduling, reviewed ledger imports
or live banking. Those boundaries remain in the owning backlog.
