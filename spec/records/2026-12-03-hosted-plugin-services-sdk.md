# Hosted native plugin services SDK

The hosted workspace now discovers native grants only from an attachment that
advertises `x-lapis-plugin-services: 1`. The public SDK owns serialization,
activation leases and reply validation. The Server adapter uses authenticated
HTTP, combines observation cancellation with attachment lifetime, and never
retries mutations or falls back to browser IO.

The original exact target could not import the missing adapter: one failed test
file, no executed cases. After implementation,
`pnpm exec vitest run --project unit web/src/hosted/rust/plugin-services.test.ts`
passes six cases on Omarchy source `e87469b1088d05e8290a5916050cd308d4e1cb9a`.
These cover advertised discovery, invalid grants, closed attachment revocation,
SDK dispatch and uncertain mutation failure without retry. The later rebase
adopts Server's independent 2.12.0 version PR without changing this adapter.

Full source, hosted and final-head CI qualification remains pending. This
adapter does not establish Studio use or live bank acceptance.
