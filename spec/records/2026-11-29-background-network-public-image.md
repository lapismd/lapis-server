# Background network publication and image acceptance

This appends to the immutable released-cohort hosted receipt. Feature PR166
(API0.6.19/Workspace0.4.12 intake) and PR163 (hosted synthetic bank and uncertain
POST recovery) merged normally after green exact-head CI. Their merge revisions
are da30e58c8e107f01d32245e45298e569946f3440 and
0e622a8b59655f21d904052a59a0162d0d9a18ef. No SDK overlay is introduced.

Image workflow46259178006 succeeds for the latter revision. Public tags
`0e622a8`, `0e622a8-slim`, `latest` and `latest-slim` resolve to index
`sha256:544e94489e35b42a6cecfec032aef35e746b4ca90afb18a63075307b80db6e40`.
The index contains both Linux platforms and their expected attestations:

- AMD64: `sha256:7e0fc0bbd1e3e44dcd7b399e21995decabcf8290680f03d95821f34494054097`
- ARM64: `sha256:7f1cdfe7cba1797a0ce9a29bcdba8070afe0b8d1b6c75b6d2264dc4408fdcac0`

The actual Omarchy pull resolves to that index. Its OCI revision label matches
full source0e622a8b59655f21d904052a59a0162d0d9a18ef. The unchanged command
`LAPIS_DOCKER_CONTEXT=omarchy sh scripts/test-image-slim.sh ghcr.io/lapismd/lapis-server:0e622a8-slim`
passes actual AMD64 read-only service startup, writable data, UID1993, CLI/JJ/SSH,
Homebrew absence/refusal, real OCI executable and hook injection, guarded clean
shutdown and the unchanged500MiB history-size gate. Layer bytes total444628992.
ARM64 publication is verified; ARM64 execution is not claimed by this smoke.

Scheduled main CI46260460373 separately finds one Tasks switch teardown race.
The preserved failure and actual15-case repair qualification are in the
[teardown receipt](2026-11-29-hosted-switch-teardown.md). That test/documentation
slice changes no product input; its own final hosted CI remains a merge gate.

Desktop's actual Linux and repaired macOS network/custody acceptance is complete
in its E-JOB-014/017 records; its catalog and final merge remain owned by the
[Desktop backlog](https://github.com/lapismd/lapis-desktop/blob/main/spec/src/backlog.md).
This receipt qualifies the published feature image's runtime smoke, separately
from source bank tests, live bank/provider/project admission, Beancount ledger
imports, future tag movement and subsequent main images.

The first receipt-only check on127f97555fdc96d072b6dc356e5e002bba6fb7a0
correctly refuses a missing mapped Governance chapter. Updating its existing
job-publication navigation line supplies the required current-contract review;
no requirement, intake slot or file limit changes. That attempt remains retained.
