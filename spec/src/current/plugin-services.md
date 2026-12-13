# Native plugin services

Notes owns the public `plugin.services` SDK. Core owns native registration and
attachment admission; hosts supply approved handlers. This registry alone does
not activate Beancount or grant installed-plugin authority. The
[bank handler](beancount.md) separately owns installed-module admission, shared
custody and guarded publication; registering it does not enable a host route.

The shared protocol crate also carries Rex mux commands (including session and window renames), values (including the Rex `location` in `status`), events (including a pane's terminal `program`) and multi-pane outputs; their contract is [Rex multiplexer mirroring](rex.md). Core's public `services::rex` module dispatches them for every host ([shared Rex service](rex.md#shared-rex-service)).

<!-- Unchanged contract for plugin workflow triggers (SRV-WFL-028 to 031) and the read-only condition command (SRV-WFL-043 to 045): the protocol adds the evaluate_condition command and the plugin service contract is otherwise unaffected; validation is `cargo test -p lapis-app-protocol --test workflows --locked`. -->
<!-- Unchanged contract for plugin workflow actions (SRV-WFL-034 to 040): the plugin service contract is unaffected; validation is `cargo test -p lapis-app-protocol --test workflows`. -->

## SRV-PSVC-001 — Native registry admission

**Requirement.** Native service calls MUST resolve a host-registered service,
version and operation using native plugin grants and an attachment-scoped opaque
lease. Unknown identities, foreign clients and detached or closed leases MUST
fail before invoking a handler. Registration MUST reject duplicate identities
and invalid names. The default registry MUST grant no access.

Signed read operation modules use their [own source and grant contract](plugin-operations.md).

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

## SRV-PSVC-004 — Authenticated Server service transport

**Requirement.** Server MUST expose native service grants and commands only to
an authenticated owner of the admitted client attachment. Default installations
MUST advertise no services. Installation-approved bank services MUST use the
shared encrypted credential store and native registry; HTTP cannot supply host
handlers, custody namespaces or executable module bytes. Responses MUST disable
caching and arbitrary command bodies MUST NOT be logged or retried.

### Acceptance details

- Unauthenticated calls, foreign attachments and cross-client leases fail.
- Explicit operator service and credential grants are independent and required; missing or locked custody never selects another storage backend.
- Closing a client invalidates its leases; an accepted call is not replayed on disconnect or on another attachment.
- Native commands and JSON values retain the same bounds as direct Core calls.

## SRV-PSVC-005 — Hosted SDK observation

**Requirement.** Hosted workspaces MUST expose the public plugin-services SDK
only when the admitted attachment advertises native service discovery. SDK calls
MUST use that attachment's grants, route and lifetime. Missing or invalid discovery
MUST leave optional services unavailable. Aborted observations and failed calls
MUST NOT retry native operations or select a browser fallback.

### Acceptance details

- Closing the attachment disables its SDK host and fences future calls.
- Grant discovery and command replies use the existing authenticated transport.
- Per-call cancellation fences observation without claiming native rollback.
