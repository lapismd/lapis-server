# Released background network host qualification

## Scope

This receipt follows the immutable November 28 distribution receipt. The host
consumes released API0.6.19 and Workspace0.4.12 through npm ranges; the
synthetic bank provider does not qualify production bank credentials or
Beancount ledger imports. Shared Core remains the normally merged
network/custody implementation.

## Before state

Server PR166 head23e9fb23 passed its isolated source-parent qualification but
failed hosted Specification and Notes UI checks with the same dependency-intake
scope refusal. Compared with PR basec5c1902a, the branch also reverted release
files inherited from its pre-merge ancestor. Rebase onto actual merged main
restores the six-file managed SDK intake without weakening its guard. The failed
CI46251113663 remains preserved; the superseding push later canceled that
workflow after its two failed jobs completed. No product implementation changed.

The existing GET bank journey covered custody across browser detach, cold
restart, rotation and removal. SRV-JOB-011 had Core recovery evidence but lacked
a hosted mutating-request journey. The added actual hosted case destroys the
first POST response after counting its accepted mutation. The handler
deliberately catches the transport error and returns nominal success. Assertions
retain the interrupted run and disabled configuration across cold restart,
refuse execution, configuration and a wrong resolution identity, and acknowledge
the exact run without replay or enabling it. A second cold restart still has one
mutation; only explicit re-enablement and manual invocation permits the second
mutation.

## Qualification

All commands run in unprivileged isolated Omarchy Docker workers with frozen
registry installation and no SDK overlay. Native Core remains
`f438962a20f81a85c610367049489eec103b5876`.

The repaired SDK source `fb81fd22229c9b181d2e6e875fc701ed70df0e30`, worker
`lapis-plugin-jobs-server-api0619-rebased-20261129`, passes:

- Both exact original Task logout and MCP completion journeys, one each.
- `check:dependency-intake`, doctor, 173 intake cases, specification and format.
- Full check/test/build: 256 unit cases, plus ten CLI/version cases.
- All nine hosted configurations: 56 passed, six existing gated/skipped cases.
- All 110 catalog interaction/accessibility cases, static catalog build, ten
  static catalog checks and one actual plugin-operation case.

The six existing gates are Word Count asset delivery, queued-message quarantine,
Backup/Original/Metadata screen opt-ins and actual ONNX opt-in. They are not
passes; no new skip or quarantine was added.

The bank acceptance source `b533e98f01b23606653ca8aa180fdcd9c35474eb`, worker
`lapis-plugin-jobs-bank-api0619-20261129`, passes:

- Exact `playwright test -c web/playwright.rust-server.config.ts --grep
"uncertain mutating jobs"`: one passed, zero failed (48.8 seconds).
- Complete `rust-server-background-jobs.spec.ts`: three passed, zero failed
  (1.9 minutes), including the original detach/checkpoint and synthetic-bank GET
  journeys. Both cold POST restarts retain exactly one accepted mutation until
  the owner's explicit second invocation.
- Full `check`, `test`, `build`, `spec:check`, `format:check`, dependency-intake
  check/test and doctor: 256 unit, 173 intake and ten CLI/version cases pass.

The new acceptance changes no shared fixture or product implementation. Its
complete three-case family and full owning source lanes qualify this test-only
slice; the separately recorded SDK intake supplies the wider hosted and catalog
qualification. No deadline, existing assertion or quarantine was changed.

Desktop's independent notification acceptance is complete in
[E-JOB-010](https://github.com/lapismd/lapis-desktop/blob/8f6ba65ccb3070362f5ac109c4fa6f60e4e69f51/spec/src/history/E-JOB-010.md).
Its repaired parent-authenticated macOS custody journey and full catalog remain
independent Desktop gates. Public Server2.10.0/CLI and Desktop rc.5 artifacts were
already qualified by the preceding distribution receipt; they predate the later
network extension. Final hosted CI, normal merges and resulting Server image
publication are still pending for this slice. No live bank or Beancount ledger
admission is claimed.
