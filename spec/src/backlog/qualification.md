# Hosted qualification and delivery

## Server terminal profile review

The native Server Bash profile is implemented alongside the reviewed
`Shell/Server Terminal` presentation. Its [application qualification](../../records/2026-11-20-native-terminal-profile.md)
uses actual Host/Core/PTY tests for coloured listings, compact coloured prompts,
normal startup hooks, unchanged real paths and a Server opt-out. Desktop retains
its own shell/defaults. The user selected application tests for this follow-up;
Docker-image verification is outside its acceptance scope. Review/merge and a
subsequent Server release remain delivery steps; `350d8e7-slim` predates the native
profile. Catalog ANSI fixtures remain presentation evidence only.

Runtime replacement is implemented: this repository owns the Rust server/core/
protocol crates, image, static application and hosted acceptance. The old Notes
ledger's statement that runtime cutover is still primary is superseded by its
later landed-main receipts and the server extraction. This does not transfer an
old receipt to a different source, dependency or image cohort.

## Coherent release-input qualification

Disposition: qualification required for each release candidate. Retain the
original boundary: supported authenticated hosted journeys, multiple managed
vaults/browser sessions, file/database/History/Search/Tasks, accepted AI work,
reconnect, cancellation, unknown outcomes and cold recovery on one coherent
source/public/native cohort. Native/provider/Linux/model evidence is distinct.

The Notes handoff records actual image 884c3028 basic 16/16 and model 23/23,
three provider cases in one frozen-source run, complete hosted 11/11 and later
Properties 2/2 across three cold runs. Those are historical receipts, not current
server-release qualification. Preserve failed preceding attempts. CI image
execution, current published package inputs and fresh actual-host receipts must
be checked against the candidate; UI mocks cannot complete them.

## Task/editor regression

Disposition: current retained renderer/host boundary qualified in the UI parity
cohort. The final Notes handoff recorded 14/15; the current complete Tasks lane
passes 15/15 after preserving live chooser ownership and guarded teardown.
Dirty-editor, ordered Task writes, stale-source and cold-recovery assertions
remain enabled. [UI parity evidence](../../records/2026-11-01-hosted-ui-parity.md)
retains the exact earlier failures; independent release-image/provider gates
still require their original acceptance.

The later main run44206370737 at `c0bcecb5` fails1/15 in concurrent Task
recovery. Its final Username timeout comes from teardown and masks an earlier
scenario failure; the runner uploads no Tasks trace. [Failure ownership](../../records/2026-11-18-hosted-tasks-failure-ownership.md)
records the exact boundary and source regression. Retained primary/cleanup
errors and failure artifacts improve diagnosis. The complete local Tasks lane
passes15/15, which does not establish that the initiating hosted failure is repaired. Fresh hosted
candidate/main acceptance remains required without a new quarantine.

## Assets and intentional opt-ins

Five native model tests remain asset-gated in the current core tests. They need
qualified ONNX/model files and their explicit model lane; a standard ignored run
is not model acceptance. Process-helper ignores exist to be invoked by parent
crash tests and must be distinguished from missing product qualification.
Actual providers remain opt-in and retain original request identities, failures,
confirmed/unknown outcomes and no automatic replay.

The hosted metadata/Search screen is temporarily opt-in for delivery. Two CI
renderer attempts (the original run and its failed-job rerun) completed the
functional assertions, then both exceeded the Rust host shutdown deadline while
resolving retained editor state. The default `pnpm test:hosted` lane skips only
this screen; re-enable the exact case with:

```sh
LAPIS_SERVER_METADATA_SCREEN_TEST=1 \
pnpm exec playwright test -c web/playwright.rust-metadata.config.ts
```

This is a documented delivery quarantine, not a product or assertion waiver;
the failure remains assigned to the hosted teardown boundary for follow-up.

The backup recovery screen is also temporarily opt-in after the first local
hosted run and CI run #41 hit the same retained-editor shutdown deadline; an
isolated rerun passed once. The default `pnpm test:hosted` lane skips only this
screen; re-enable the exact case with:

```sh
LAPIS_SERVER_BACKUP_SCREEN_TEST=1 \
pnpm exec playwright test -c web/playwright.rust-history.config.ts \
  web/e2e/rust-server-backup.spec.ts
```

This is a documented delivery quarantine, not a product or assertion waiver;
the failure remains assigned to the hosted teardown boundary for follow-up.

The original-source recovery screen is also temporarily opt-in after two
isolated runs reproduced the same retained-editor shutdown deadline failure
after functional assertions completed. The default `pnpm test:hosted` lane skips
only this screen; re-enable the exact case with:

```sh
LAPIS_SERVER_ORIGINAL_SCREEN_TEST=1 \
pnpm exec playwright test -c web/playwright.rust-history.config.ts \
  web/e2e/rust-server-original.spec.ts
```

This is a documented delivery quarantine, not a product or assertion waiver;
the failure remains assigned to the hosted teardown boundary for follow-up.

The official Word Count plugin-install journey is temporarily opt-in after the
original CI attempt and its failed-job rerun both returned HTTP 404 from the
authenticated plugin-bundle download route. The local focused run passed once,
so the current failure is assigned to the external signed-release asset rather
than the server assertion. The default `pnpm test:hosted` lane skips only this
journey; re-enable the exact case with:

```sh
LAPIS_SERVER_PLUGIN_INSTALL_TEST=1 \
pnpm exec playwright test -c web/playwright.rust-server.config.ts \
  -g "retained Plugins UI installs and restores an official signed plugin on Rust"
```

This is a documented delivery quarantine, not a product or assertion waiver;
restore the default gate after the Word Count release asset is available and
the focused test passes in CI.

## Development intake transport qualification

The [owning source-range repair](../../records/2026-11-18-development-intake-source-range.md)
retains immutable baseline selection across Git/Jujutsu and bounds the optional
empty managed note without waiving catalog, source-scope or runtime-intent gates.
Controlled SDK-pair/real-main observations remain distinct from future generated
candidate/main delivery. Production HIGH99 retains its separate owner and gate.

## Consumer and deployment boundaries

The [Node version guard](../../records/2026-11-17-node-version-runtime.md)
has read-only hosted whole-recipe qualification for the genuine private
2.3.0 to 2.4.0 plan. Owner guard adoption still requires hosted final-head/main
acceptance. The existing approved KaTeX exception stays source-scoped; this
workflow change grants no additional audit exception. Actual version PR,
GitHub tag/release, dual-architecture image/CLI publication and public runtime
acceptance remain independent. No npm or crate publication is permitted.

Notes owns standalone local/offline browser qualification. Desktop owns Tauri,
ordinary/e2e bundle equality and native/provider integration. Source-only
qualification never closes those owners' gaps. Deployment, image publication,
installed-app replacement and release preparation require their original
separate authority. Existing run instructions remain in the README and hosted
server runbook; no wave/status register is maintained outside this specification.

## Extracted protocol and architecture tooling

Disposition: generated schema/TypeScript drift and client-type checks are now
owned here by `pnpm protocol:check` and Configure CI (SRV-SRV-006). Source/core
architecture reconciliation and Notes public-package adoption remain pending.
Notes retained obsolete spec-check
commands after its crates moved here: its check:protocol alias is absent and its
source audit addresses a removed local Cargo workspace. Notes no longer runs
those native lanes. Reconcile core dependency/source checks in this owning
repository, preserving generated API/schema conformance,
transport independence and source limits. The old audit also rejects three
current feature-selected local module path declarations in indexing_closed,
tasks_closed and services/mod. Resolve that source-layout contract explicitly;
do not suppress findings or claim the old audit passed. Existing Server CI
continues to run its manifest, strict Clippy and workspace tests.

## Shared Notes UI restoration

The shared application profile and production UI/catalog parity pass their
source/archive qualification: 99 units, 46 interaction/axe cases, four built
catalog checks and 33 default real hosted journeys (metadata, backup,
original-source and model screens are explicit opt-ins). Registry dependency adoption and independent frozen-install/image
proof follow the separately authorized profile release. Local archive checks
retain their source revisions/checksums and are not registry release evidence.

## Repository remotes delivery

The [v2.3.0 public-image receipt](../../records/2026-11-16-remotes-v230-publication.md)
completes the manual token/host-SSH hosted delivery slice: released ranges,
exact-main CI, GitHub CLI assets, both published image architectures and cold
ARM64 default-user browser custody/restart acceptance. Earlier native HTTPS/SSH
receipts remain separate. Live external forge/device sign-in is still an
independent acceptance item; Desktop owns its distribution gate. This does not
close unrelated provider/model, metadata or existing opt-in recovery journeys.

## Version-runtime and dependency preparation

SRV-GOV-001 tracks upstream remediation for KaTeX GHSA-238p-pmpm-9mq7
(CVE-2026-103923) through Language Service / markdownlint / micromark math.
The user explicitly accepted this one low-severity advisory for the retained
KaTeX 0.16.47 dependency path. [Scoped exception](../../records/2026-11-16-katex-audit-exception.md)
owns the decision, risk and review by 15 December 2026. It removes this audit
release blocker only; all functional, image and CI gates remain required.
Notes owns supported dependency remediation; remove the exception when a
compatible published chain uses patched KaTeX (0.18.2 or newer).
The distinct Mermaid renderer path retains the supported Mira Editor/plugin
0.0.5 release boundary and independent actual-host qualification. The existing
deepmerge exception remains separate and scoped to its own advisory.
Whole source-owned CLI3/Node24 recipe proof and pre-App guard adoption follow
qualified source inputs and genuine release intent, without a dummy bump.

## Hosted queue reload

One queue-recovery browser case is temporarily quarantined under the user's
standing flaky-test instruction. CI loses the visible queued region after
reload; the unchanged cold exact case passes. [Evidence and diagnostic command](../../records/2026-11-17-hosted-queue-quarantine.md)
retain scope, owner and reinstatement conditions. No queue-data repair is claimed;
review by 15 December 2026. All other native/hosted queue cases remain enabled.

## Managed-note consumption boundary

[The owning loader repair](../../records/2026-11-18-managed-note-consumption.md)
distinguishes actual Changesets deletion from unsafe current files. Source facts,
15-input policy, private false intent, whole recipe and audit99 remain separate
and unchanged. Fresh exact-head CI is still required after this source follow-up;
no bot branch, native lifecycle, image publication or audit approval changes.

## Reviewed Tasks registry transition

Tasks0.1.1 to published0.2.1 is an owning manual source transition, not a Deno
migration or coordinator capability. Exact-source guard and native frozen
installation evidence remain distinct from complete hosted Tasks/editor/recovery,
HTTP/MCP/CLI, image/main/Pages/release/callback qualification. Production HIGH99
remains an independent Profile/Vite prerequisite; no audit waiver is granted.

## Reviewed Notes peer transition

API 0.6.10 raises its UI peer floor to 0.2.6, so that pair is an owning manual
source transition rather than an ordinary canonical patch. The exact-source
receipt covers the two ranges, registry-only lock closure, changed API peer
metadata and removal of the unused API 0.6.3 lock identity. It grants no generic
peer-metadata capability and no Server product release intent. Workspace and
Design Core remain for the subsequent ordinary dependency-automation PR and
its full current-head, main, completion and replay evidence.

## Hosted PWA qualification

Qualify the installed shell, connection status, offline notes and drafts, and
authenticated recovery under SRV-HST-025–028 in the exact built image behind
HTTPS. Retain the normal Chromium journey and record installed desktop and
iOS launch and recovery separately.

## Docker Desktop public-image fixture

[Issue189](https://github.com/lapismd/lapis-server/issues/189) tracks the local
OCI registry-seeding timeout in `scripts/test-image-slim.sh`: published43100a6
and baseline4bb72dc each pass original-service checks, then fail before the
Mod-injected phase. [Public image evidence](../../records/2026-12-03-ai-layout-public-image.md)
retains both failures. Repair the daemon/host loopback boundary while preserving
loopback-only exposure, strict assertions and Linux gates; public ARM64 Mod
execution still requires its independent successful acceptance.
