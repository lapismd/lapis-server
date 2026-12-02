# Shared native network source

The existing job transport and endpoint/address policy move into the shared
Core `network` module. The job owner adapts its existing admission, runtime,
credential scope and external-effect flags to `NetworkAuthority`; a network-only
`NetworkBroker` supplies the same boundary to native-owned service modules.
Native callers retain their counted admission lease through completion. No
renderer route or additional endpoint grant is introduced.

Before extraction, the exact `service_background_jobs` and
`service_background_network` targets pass all 19 cases on Omarchy. After
extraction, the same 19 cases, one direct native transport/broker case and four
policy/DNS cases pass with zero failures. The direct case uses an actual
synthetic HTTP peer and disposable host credentials, then revokes admission and
proves a second call retrieves no credential or network response. Existing
credential-reflection, redirects, cancellation, interrupted external effects and
checkpoint assertions remain unchanged.

The initial extraction compile failure exposed one remaining discovery import
and a service-private error constructor; the imports now use the new shared
owner directly, and the error helper is crate-visible. The failed attempt is
retained in `.local/shared-network-after.log`; the exact successful run is
`.local/shared-network-broker.log`. Strict Clippy, complete Core and canonical
checks follow before merge. Actual installed-host bank activation remains a
separate consumer gate.
