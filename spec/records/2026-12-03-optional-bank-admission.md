# Optional bank service declaration

Requirement: SRV-BEAN-004; Notes LN-PLUG-149 owns SDK optional admission.

The installed manifest may declare `plugin:services` as required or optional.
Both paths retain the native registry grant, trust, installation fingerprint,
module verification and project/ledger checks. Optional declaration alone
cannot open a service in an empty registry. This allows the plugin to retain
local ledger features on hosts without bank service support.

Omarchy executes the exact `service_beancount` native target. Reinstating the
prior required-only admission in an immutable regression snapshot produced
nine passes and one failure for the optional declaration. The implementation
snapshot produced ten passes and zero failures. Broader Core, strict Clippy,
protocol and specification checks are running; hosted final-head checks remain
independent. No transport, credential backend, scheduler or provider algorithm
changes are introduced.
