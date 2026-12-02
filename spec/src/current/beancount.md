# Beancount bank services

Beancount owns provider normalization, accounting and Studio presentation.
Server owns native vault admission, durable file authority and host transport;
Desktop owns its Tauri adapter. The existing plugin background-job owner and
credential broker remain shared infrastructure. Native provider IO uses the shared
network authority port; a bank owner cannot create an ambient fetch capability. A storage primitive alone does
not qualify installed-host or live-bank behavior.

## SRV-BEAN-001 — Authoritative vault records

**Requirement.** Native bank records MUST persist below the admitted vault's
`.lapis/beancount/<project>/` directory, bound to the vault UUID, project and
selected ledger entry. Conditional atomic replacement MUST reject stale bytes,
unknown schemas and foreign identities without resetting data. Database removal
MUST NOT remove or change authoritative bank records.

### Acceptance details

- Project identifiers and ledger paths cannot escape the admitted vault.
- Symlinked records, directories and non-ledger entries are rejected.
- Record snapshots use content versions; failed replacement preserves old bytes.
- A record is bounded to32MiB and an object payload; excess data fails visibly.

## SRV-BEAN-002 — Exclusive native record ownership

**Requirement.** Exactly one native record owner MUST hold each vault/project
store. Replaced vault roots, record directories or owner-lock files MUST revoke
the existing owner before another read or write. Cold reopening MUST revalidate
physical capabilities and the stored identity before returning records.

### Acceptance details

- An independent owner cannot open an already-owned project.
- Releasing an owner permits a fresh, validated open.
- Lock replacement and root replacement cannot redirect writes to old or new data.

## SRV-BEAN-003 — Atomic native sync and recovery

**Requirement.** A native project owner MUST persist connection settings, raw
fetched records, normalization results, stable source/account-scoped identities,
checkpoints and operation receipts in the authoritative bank record store.
Checkpoint advancement and fetched records MUST commit atomically. A cold open
MUST expose interrupted operations without automatically replaying provider work.
A source owner alone MUST NOT activate renderer operations or ledger imports.

### Acceptance details

- Repeated sync updates one identity without duplicating a fetched transaction.
- Failed fetch or malformed output preserves previous records and checkpoints.
- Unknown connections/accounts, transport overrides and stale records refuse.
- Database removal preserves records; provider diagnostics never enter receipts.

## Remaining integration

The [native-service backlog](../backlog/native-services.md) retains the admitted
protocol, provider transport, write-only credentials, reviewed ledger imports,
scheduling, Desktop/Server adapters and production qualification. Existing
Studio connector algorithms MUST be reused from their owning packages; this
native storage primitive neither performs provider calls nor grants a renderer
filesystem authority. Secrets remain in host custody outside these records.
