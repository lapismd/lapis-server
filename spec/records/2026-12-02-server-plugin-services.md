# Server plugin-service HTTP qualification

Requirements: SRV-PSVC-004; SRV-BEAN-004 through SRV-BEAN-007.

## Behavior

An installation-owned registry is composed at startup. Bank registration requires
`LAPIS_SERVER_SERVICE_PLUGINS=beancount`, native data-root storage and independent
shared-custody grants. Authentication and the existing client principal owner
protect grants and open/call/close commands. Bodies use native protocol types;
JSON and transport budgets remain independently checked. Responses disable
caching. Native handlers run as counted work outside the attachment lock.

## Remote evidence

All product commands ran in Omarchy Docker against immutable JJ snapshots.

- Exact HTTP target initially had one passing encrypted/cold bank workflow and
  one failing transport case: the fixture assumed a fresh job catalog was
  untrusted without setting its fence. The test now explicitly revokes trust.
- A subsequent exact run retained one failure because the assertion expected
  400 for unknown fields; the existing Axum command contract returns 422 for
  deserialization refusal. The test now asserts that existing exact refusal.
- Final exact target: two passed, zero failed. Opt-in advertisement, owner
  authentication, unknown plugin, cross-attachment lease, explicit untrusted
  fence, oversized native JSON, unknown fields and retired leases are covered.
- The second case performs real native bank configuration, credential set,
  discovery, durable sync and cold host restart using an installed synthetic
  module and the encrypted native credential backend. Old leases cannot cross
  restart, records and credentials survive, and locked custody refuses.
- Full `cargo test --locked -p lapis-server`: 206 passed, zero failed, one
  existing ignored subprocess helper. Strict all-target Server/Core Clippy
  passed with warnings denied.
- Frozen install, generated OpenAPI generation/check and protocol checks passed.
  Initial specification checks exposed a separated table row and wrapped
  acceptance bullets; both forms were corrected. Specification, ownership,
  release workflow and Prettier then passed.

The final code differs from the full test snapshot only in generated OpenAPI,
canonical text, evidence and the release note. Hosted required checks remain an
independent final-head gate. No tests were run against a user profile.

## Boundaries

The synthetic installed module does not contact a bank. Native source network
composition is qualified separately. Renderer SDK consumption, Desktop Tauri
and OS credential acceptance, Studio integration, shared background scheduling,
reviewed ledger writes and live providers remain separate backlog items.
No renderer scheduler, credential store or provider implementation is added.
