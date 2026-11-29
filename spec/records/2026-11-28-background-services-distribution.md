# Background services v1 distribution

This records the retained 26 November public-byte checks separately from the
pending network/custody host qualification. It does not qualify live providers.

Server version PR154 merged at source
`24082b731d2f3ecbf03a250ec3d084b17e92877e`. CLI workflow `45780510478` and
image workflow `45780506839` succeeded for version 2.10.0. The three actual
public CLI archives were streamed and verified against their release manifest:

| Target                    |   Bytes | SHA-256                                                          |
| ------------------------- | ------: | ---------------------------------------------------------------- |
| aarch64-apple-darwin      | 5587904 | a8818cda616136c877d2d078db3d485c120d913086e87ecfd503652a8f0195b2 |
| aarch64-unknown-linux-gnu | 6244485 | 6ca11c290d9e604b70d5f63916ac6e5cce8d214ab044cd11dde7c383161cf848 |
| x86_64-unknown-linux-gnu  | 6398810 | 590cd990219524b2e339968d40eca24ad4f8ea451efa3b2f6fb8a4f7bff96a74 |

Published image tags are `v2.10.0` and `v2.10.0-slim`. The architecture manifests
identify AMD64 digest
`sha256:9d7ff7458e1ef4213f0c3dd43b1d9c6b51d33fede5dadeaecbe693a97aa4a0ae`
and ARM64 digest
`sha256:dde946250d4e7ea9bf35f8cf88bff6739577774ac726d60ba9b8e4eb2ee5eeb6`.
The actual public AMD64 slim image passed the existing unprivileged image/CLI
acceptance on Omarchy. The retained source receipts are
`.local/server210-cli-public-verification.json`, the image and slim manifests,
and `.local/server210-public-image-acceptance.log`.

Desktop preview 2026.31.6-rc.5 distribution is recorded in Desktop E-JOB-005:
workflow `45780441678`, source `4b20715fa78d83f7ef147b9943e2e0a2b485555c`,
all three actual public artifacts and tap preview metadata verified. Neither
that preview nor the Server 2.10.0 artifacts include this later network slice.
Actual macOS alert permission/delivery and native credential custody retain
independent acceptance gates.

On 29 November, the released API0.6.18/Workspace0.4.12 intake passed
frozen registry installation, 173 intake cases, specification, format, build,
both original 401/403 session-expiry cases, all nine hosted configurations,
and the complete catalog interaction/accessibility and static-build lanes.
The separate intake candidate `28fd0fcca4b9a1ccc219047f99262af140ea034e`
then failed `pnpm check` with one protocol type mismatch: the old native
Core did not implement the newly published credential command. The fix is
ordering the source feature before its registry intake, preserving both PR
boundaries and the unchanged command contract.

The combined source candidate `26620771f0933704854a0bed800adacbd774e46f`
passed `pnpm check` (zero Svelte errors/warnings, ownership and workflow
checks), proving that source dependency. Its specification check stopped
with one missing mapped Governance chapter for the bank acceptance change.
The mapped contract is now included; the exact rerun and registry-backed
synthetic provider journey remain pending. Both failed runs are retained
under `.local/network-released-intake-after-governance.log` and
`.local/network-host-registry-20261129.log`. No SDK overlay is used for
this final registry qualification.

## Registry bank checkpoint and host repair

The mapped registry candidate `0003010ca30a19f7d4c1789c36b32110789876f4`
passed the actual authenticated synthetic-bank browser journey (one case),
full check/specification/format/build, 173 dependency-intake cases, ten
CLI/version cases and 246 unit cases. Its hosted group reported 12 passed /
one session-expiry shutdown failure. The exact failure and subsequent repair
are retained in [same-tab ownership recovery](2026-11-29-session-attachment-recovery.md)
and PR162, including the distinction between deleting cookies and actually
revoking the former server principal.

The identical native Rust source and lock were separately qualified on
`6587a56e4825c151b51b22c1807d82b8ef45b9c8`: 1,029 workspace cases pass with
12 existing ignored cases, strict Clippy passes, and all 110 catalog
interaction/accessibility cases plus the static build pass. No Rust source,
manifest or lock bytes changed when the host repair was stacked beneath the
network feature.

PR162 retains only same-tab identity metadata without offline consent, keeps
dirty claims protected and passes all six actual-revocation 401/403 cold
cases with the original shutdown guard. The feature, registry intake and
this bank acceptance remain separately reviewable. Hosted checks on their
combined source are required before merge. These synthetic results do not
qualify Beancount live-bank or ledger-import authority.
