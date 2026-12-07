# Plugin OAuth verification

Evidence for the [Plugin OAuth](../current/plugin-oauth.md) chapter. Every case
uses a fake provider; a real Google account sign-in remains pending.

<!-- prettier-ignore -->
| ID | Status | Evidence |
| --- | --- | --- |
| SRV-OAUTH-001 | Implemented | `crates/lapis-server/src/plugin_oauth.rs`: settings fail closed without a secret, with two secrets, an empty or invalid allow-list, a missing key or control database; `tests/plugin_oauth_http.rs` shows no advertisement and an unsupported route. |
| SRV-OAUTH-002 | Implemented | `crates/lapis-app-core/tests/plugin_oauth.rs`: S256 challenge matches the exchanged verifier, the state is single-use, forged and expired states send nothing, denied consent fails only its own attempt; the HTTP test checks callback headers. |
| SRV-OAUTH-003 | Implemented | Core tests find no plaintext token in sealed rows or summaries and refuse cross-scope saves; `control/plugin_oauth.rs` round-trips rows in the control database by scope. |
| SRV-OAUTH-004 | Implemented | Core tests refuse other origins, http, URL credentials and host-owned headers, drop `set-cookie`, refresh on expiry and once after a 401. |
| SRV-OAUTH-005 | Implemented | `crates/lapis-server/tests/plugin_oauth_http.rs`: owner-only routes, public callback, attempt, fetch, list without tokens, revoke and delete, refused plugin outside the allow-list. |
| SRV-OAUTH-006 | Partial | `web/src/hosted/rust/plugin-oauth.test.ts`: advertisement gating, popup consent with Server polling, failures, forwarding and fencing pass. App activation waits for the API 0.9 and App Profile 0.3.7 intake; live Google sign-in is unverified. |
