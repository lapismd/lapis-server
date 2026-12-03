# Public image acceptance for AI layout persistence

SRV-HST-022 source and registry qualification is retained in the
[layout receipt](2026-12-03-ai-draft-layout-persistence.md). This record separates
public artifact availability, original-service execution and the independent
local OCI Mod fixture failure.

## Published bytes and source identity

- Image: `ghcr.io/lapismd/lapis-server:43100a6`.
- Multiarchitecture index:
  `sha256:8daa402135a0194a4448ab08b5816716d86fcaec0ec17bf89d190e22747e3249`.
- Anonymous Buildx inspection resolves Linux AMD64 and ARM64 configurations;
  both revision labels equal `43100a61d27fb3b9af4abef33235ff588bb44367`.
- Release [47081971214](https://github.com/lapismd/lapis-server/actions/runs/47081971214)
  passed both architecture qualifications, supporting artifact publication and
  the runtime image build/push.
- The source tree at image commit43100a6 is byte-identical to tested PR187
  head `0ced943e47f4facb3cf68cc97085a89a2a278ffa` (zero-file Jujutsu diff).
  Final Server main `a443525b5ae4b5bf91f722bb881c6d94c043cc4c` is likewise
  tree-identical to tested PR188 head `3cfea89bd2a01c0b015cdf5bc1bdc61796e19d00`;
  it adds only test/spec files to43100a6, with no production or lock changes.
- PR187 CI47076823286 and PR188 CI47077990789 passed every selected gate.
  Every selected gate, including native Rust, both architecture image-tooling
  lanes and the full hosted renderer, also passes in
  [final-main CI47084221401](https://github.com/lapismd/lapis-server/actions/runs/47084221401).
  The superseded431 main run was cancelled by the following merge's concurrency
  policy; it is not counted as a passing run.
- App Profile0.3.4 is consumed through normal `^0.3.4` registry semver and
  its frozen integrity. The private Server product version remains2.12.1; the
  commit image identifies this dependency fix without retagging oldv2.12.1.

## Public ARM64 original-service execution

The anonymous ARM64 pull reports the same index digest above. The existing
source-owned command is:

```sh
LAPIS_DOCKER_CONTEXT=desktop-linux \
sh scripts/test-image-slim.sh ghcr.io/lapismd/lapis-server:43100a6
```

Its preceding strict checks passed: unpacked size **441621442 bytes** (below
500MiB), static application and server presence, CLI/JJ0.45.1 execution,
rootless UID1993, original read-only startup with writable `/data` and tmpfs
`/tmp`, readiness and graceful shutdown with exit0. No actual user profile or
vault was mounted. These checks supplement the passing cold two-draft/History
registry regression and full hosted consumer lanes.

## Pre-existing local Mod-fixture failure

The complete command then fails while seeding its localhost OCI registry,
before starting the Mod-injected application. Counts: **1 fixture failure** on
43100a6 and **1 identical baseline failure** on published4bb72dc using the
same command/context. Both images passed the original-service stages.

```text
43100a6: Get "http://localhost:54979/v2/": context deadline exceeded
4bb72dc: Get "http://localhost:55624/v2/": context deadline exceeded
```

[Issue189](https://github.com/lapismd/lapis-server/issues/189) owns the Docker
Desktop loopback registry-seeding follow-up. Assertions, thresholds and default
lanes remain unchanged; no new quarantine is introduced. The helper removed
its temporary containers, network and volumes. Public ARM64 Mod execution
remains unqualified by this attempt; Linux CI image-tooling evidence retains
its separate scope. Live deployment and external-provider execution also remain
independent acceptance gates.
