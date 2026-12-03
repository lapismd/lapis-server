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

## SRV-BEAN-004 — Admitted native bank calls

**Requirement.** The version-one Beancount service MUST admit only its approved
installed plugin, enabled signed module and physically validated vault/project
ledger. Native trust and safe-mode fences MUST apply on each operation and
provider IO admission, and before publishing provider output. Required or optional
service declarations MUST still need explicit native grants. Requests MUST NOT select module bytes, digests, credential
namespaces or transport overrides.

### Acceptance details

- Disabled plugins, changed assets, untrusted vaults and foreign project paths fail before provider work.
- Observer detach cannot replay or cancel already accepted durable bank effects.

## SRV-BEAN-005 — Shared write-only bank credentials

**Requirement.** Bank services MUST reuse the host credential backend through a
stable native-derived vault/project/source scope. The provider module MUST see
only its opaque api-key slot. Credential setting, deletion and status MUST NOT
return values or persist them in bank records or operation receipts.

### Acceptance details

- Equal source identifiers in different projects or vaults cannot share credentials.
- Locked or absent custody refuses provider IO without exposing backend diagnostics.

## SRV-BEAN-006 — Native bank service dispatch

**Requirement.** Approved native calls MUST compose the existing bank record and
sync owners with the installed provider module and shared bounded network
broker. Configuration and sync MUST preserve atomic records and checkpoints.
The service MUST reject unknown operations and inputs without provider replay.

### Acceptance details

- Real native calls configure, discover and sync through the registered identity.
- Cold reads preserve records, stable import identities and terminal receipts.

## SRV-BEAN-007 — Bounded bank observations

**Requirement.** Bank observations MUST page connections, transactions and
operation receipts within the generic service transport budget. Cursors MUST
bind to the observed record version; changed data MUST refuse stale pagination
rather than combine versions. Oversized individual items MUST fail visibly.

### Acceptance details

- Every returned page stays within native JSON byte, depth and node limits.
- Projection failure never deletes, truncates or rewrites authoritative records.

## Remaining integration

The [native-service backlog](../backlog/native-services.md) retains the admitted
host adapters, reviewed ledger imports, scheduling and production qualification.
Native service dispatch composes installed provider modules with shared transport
and custody; it grants no renderer filesystem authority. Studio connector
algorithms MUST be reused from their owning packages. Secrets remain in host
custody outside bank records.

## SRV-BEAN-008 — Native connection presentation

**Requirement.** Native connection configuration MUST atomically retain the
plugin's bounded display, rule and account-presentation data alongside its
execution settings. Presentation MUST NOT select provider transport, credentials
or ledger write authority. Replacing the configured connection list MUST retain
existing transactions, checkpoints and operation receipts, including removed
sources. Whole-list replacement MUST reject a stale observed record version.
Unsupported provider kinds and credential-bearing presentation fields
MUST refuse without changing records.

### Acceptance details

- Cold reopening preserves names and rule data with the configured account mappings.
- A failed whole-list replacement preserves every previous connection.
- Execution uses native connection settings, independent of display metadata.

## SRV-BEAN-009 — Native source batches and immutable runs

**Requirement.** An accepted source sync MUST own its account batch natively,
retain timestamped batch and account receipts, and preserve immutable transaction
snapshots for each completed account run. Later sync MUST NOT rewrite earlier
run contents. Cold recovery MUST mark running batches interrupted without replay.
Legacy runs lacking snapshots MUST report history unavailable rather than
reconstructing it from current transactions. Run observations MUST remain paged.

### Acceptance details

- The native batch continues independently of renderer observation.
- Provider failure stops the batch and preserves its completed account receipts.
- History capacity exhaustion refuses rather than truncating or replaying work.
