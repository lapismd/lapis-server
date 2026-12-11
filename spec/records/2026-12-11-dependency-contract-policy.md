# Dependency contract policy

Routine version updates and lockfile refreshes use content-based classification
for every author on PRs and main. Stable exact contract slots replace repeated
versions/hashes. Source-owned manifests, registry/peer coverage and integrity
remain authoritative; functional, source, release and App ownership gates remain.

Exact unchanged-contract regression fails before and passes after the migration.
All 36 intake cases, aggregate specification, App ownership and eight release
workflow regressions pass. Source graph, Cargo pins and public contract are
unchanged. Hosted functional/image validation remains required.

The source graph is preserved for this migration; released validator 0.2.2
adoption follows separately without specification edits. No visual baselines
were changed. Hosted checks remain pending and blocking.

## Earlier registry qualification

Registry ranges/frozen cohort: [API 0.2.8](../records/2026-11-12-released-api-file-observation-intake.md). [Public image](../records/2026-11-12-native-file-events-public-image-acceptance.md) independently verifies exact-main CI/source and unchanged startup limits; default-plus-Tasks native-event gates stay separate. Older dependency/image receipts retain their scope. [Security intake](../records/2026-11-16-version-runtime-preparation.md); [governance facts](../records/2026-11-29-intake-governance-alignment.md).; [dependency contract](../records/2026-12-11-dependency-contract-policy.md)
