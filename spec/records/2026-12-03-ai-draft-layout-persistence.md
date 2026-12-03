# AI draft layout persistence

SRV-HST-022 regression: wait for the ready workspace, open two AI drafts and
conversation History with no configured agents, inspect the actual saved
`.lapis/workspace.json`, then reload and verify all three leaves restore.
Send remains disabled and no unsupported-turn alert appears.

## Before and source qualification

- Server baseline: `4bb72dcf` (2.12.1); registry App Profile 0.3.3.
- Exact command: `pnpm exec playwright test -c web/playwright.rust-server.config.ts rust-server-chat-layout.spec.ts`.
- Registry baseline: **1 failed**; saved layout stays at zero chats and no History.
- An initial attempt before session readiness passed spuriously because startup
  flushes layout once; the retained regression explicitly awaits readiness.
- Notes source: `192d9d7356f584d2ebe346155887ec392e5f726c` (PR #223).
- Built private archive: `0.3.4-local.g192d9d73`, SHA256
  `5d6756888923e0aa377697215ebca320b38f6dfcd8fefefd58037e4c902f85cc`.
- Same cold Rust/built-renderer regression against that archive: **1 passed**.
- Complete `playwright test -c web/playwright.rust-server.config.ts` with the
  archive: **21 passed, 2 existing opt-ins skipped**; includes configured-agent
  History, empty-catalogue startup, participants, queues and vault restoration.
- Server `pnpm test`: **262 unit and 183 tooling tests passed**; renderer type
  check: **0 errors, 0 warnings**. The freshly built renderer and native Server
  and CLI were used for cold acceptance.
- Complete Server catalog: **110 interaction/accessibility tests passed**;
  static build and **10 static-browser tests passed**.
- The archive is temporary acceptance only; delivery uses published registry
  semver and a frozen lockfile. Registry adoption and hosted CI remain pending.

## Published registry qualification

- App Profile **0.3.4** is published with npm `latest`0.3.4. Release workflow
  `47073055149` passed on Notes main
  `321e6c643629dd52a20fd932c3eb2bb7934f4f19`.
- Registry integrity is
  `sha512-GhWAm2Dlu4pekrw4zodztTDu/hYr6zXawnIcpF7CgLvYRKI8kPAt0e+RguQOCZuUtVL0qNS35FkFkDjn2jTK/w==`.
  Publish and SLSA attestations name the same digest and exact source release.
- Dependency-only Server [PR #187](https://github.com/lapismd/lapis-server/pull/187),
  head `0ced943e47f4facb3cf68cc97085a89a2a278ffa`, retains normal `^0.3.4`
  registry semver, a minimal frozen lock and source-owned canonical intake.
- Frozen install and a fresh production build pass. The original exact cold
  regression against the registry package: **1 passed (9.2s)**. The complete
  Rust-browser rerun: **21 passed, 2 existing opt-ins skipped (4.9m)**.
- Root check/specification lanes and **262 unit plus 183 tooling tests** pass.
  Published-registry hosted CI and image delivery are separate gates; the
  Server PR and its status retain their exact receipts.
