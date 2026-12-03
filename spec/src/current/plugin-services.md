# Native plugin services

Notes owns the public `plugin.services` SDK. Core owns native registration and
attachment admission; hosts supply approved handlers. This registry alone does
not activate Beancount or grant installed-plugin authority. The
[bank handler](beancount.md) separately owns installed-module admission, shared
custody and guarded publication; registering it does not enable a host route.

## SRV-PSVC-001 — Native registry admission

**Requirement.** Native service calls MUST resolve a host-registered service,
version and operation using native plugin grants and an attachment-scoped opaque
lease. Unknown identities, foreign clients and detached or closed leases MUST
fail before invoking a handler. Registration MUST reject duplicate identities
and invalid names. The default registry MUST grant no access.

### Acceptance details

- Unapproved plugins and unknown service/version/operation tuples never invoke handlers.
- A lease from another attachment or vault grants no service access.
- Duplicate registrations and empty operation sets fail without replacing handlers.

## SRV-PSVC-002 — Counted work and observer retirement

**Requirement.** Accepted handlers MUST receive native-assigned plugin identity
and counted vault work. Closing an observer lease or detaching its client MUST
fence later replies without replaying or claiming to undo accepted effects.
Handlers MAY retain counted work until an accepted operation completes. An idle
observer MUST NOT keep a vault work lease.

### Acceptance details

- Closing or detaching during an accepted call permits work to finish but rejects its late reply.
- A retained native work handle continues to read the admitted vault after observer retirement.
- No call failure automatically invokes a handler again.

## SRV-PSVC-003 — Bounded service messages

**Requirement.** Native service inputs and outputs MUST contain only bounded
JSON: at most 1 MiB serialized UTF-8, 16384 nodes and depth 32. Service and
operation names and nonzero protocol versions MUST be validated independently
of the SDK. Credential-bearing input MUST NOT acquire an automatic debug log.
Unknown wire fields MUST be rejected.

### Acceptance details

- Unknown wire fields, excess depth/nodes/bytes and invalid versions fail validation.
- Oversized handler replies fail before transport publication.
- Native call and command types do not derive Debug for arbitrary input values.
