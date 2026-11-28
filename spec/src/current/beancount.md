# Beancount application services

The portable contract and shared Core storage are host-neutral. Desktop and
hosted Server retain plugin admission, credential custody and provider wiring.

## SRV-BEAN-001 — Beancount application-service protocol

<a id="srv-bean-001"></a>

**Requirement.** The portable Beancount contract MUST carry one bounded JSON application-service operation for an admitted ledger and request identity.
It MUST NOT accept vault, plugin, credential-store or secret authority from the renderer. Hosts MUST validate physical confinement and plugin admission.

### Acceptance details

- Protocol tests cover version, identity, ledger path, route, query, body and reply bounds.
- Generated TypeScript and JSON Schema remain derived from the Rust contract.

## SRV-BEAN-002 — Vault-local durable Beancount records

<a id="srv-bean-002"></a>

**Requirement.** Shared Core MUST retain authoritative Beancount application-service records under `.lapis/beancount/` in the admitted vault. Records MUST be versioned, bounded, isolated by stable ledger identity and published by conditional atomic replacement. Cold reopen MUST recover only complete records, reject stale publication and replaced vault roots; identical request replay MUST return the durable reply without provider work, while conflicting identity reuse MUST fail. Installation database state MUST remain derived and recreatable.

### Acceptance details

- Core tests cover ledger confinement and identity, bounded records, stale replacement, interrupted staging, cold reopen, cross-vault isolation and replaced-root refusal.
- Core tests cover durable request replay, conflicting request-identity reuse and close drain.
- Records contain the bounded request and reply but no vault, plugin, credential-store or secret authority.
