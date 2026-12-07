# Plugin OAuth

Notes owns the public `plugin.oauth` contract and `PluginOAuthHost` port
(LN-PLUG-150) at <https://lapismd.github.io/lapis-notes/>. This chapter owns the
Server host for it: the confidential provider client, consent, token custody
and the fenced request proxy in `lapis-app-core` and `lapis-server`, plus the
thin hosted renderer adapter. Plugins and renderers only ever hold connection
handles. Remaining activation work is tracked in the
[backlog](../backlog/native-services.md#plugin-oauth-activation).

## SRV-OAUTH-001 — Fail-closed composition

**Requirement.** Plugin OAuth MUST be available only when the browser
authentication control database, the operator master key
(`LAPIS_SERVER_CREDENTIAL_KEY` or `LAPIS_SERVER_CREDENTIAL_KEY_FILE`) and a
provider client are configured. The Google client MUST be a confidential web
client whose id and secret come from Server configuration and never reach a
browser. Only plugins in the installation allow-list MAY use a provider.
Otherwise no route is admitted and attachments do not advertise the capability.

### Acceptance details

- `LAPIS_SERVER_GOOGLE_OAUTH_CLIENT_ID` requires exactly one of `LAPIS_SERVER_GOOGLE_OAUTH_CLIENT_SECRET_FILE` or `LAPIS_SERVER_GOOGLE_OAUTH_CLIENT_SECRET`, and a data root.
- `LAPIS_SERVER_OAUTH_PLUGINS` defaults to `contacts`; an empty list disables the provider and invalid ids fail startup.
- A missing master key or control database leaves OAuth unavailable; attachments then omit `x-lapis-plugin-oauth` and the route answers unsupported.
- Admitted Google scopes are `contacts.readonly` and `contacts`, and the only admitted request origin is `https://people.googleapis.com`.

## SRV-OAUTH-002 — Consent and callback

**Requirement.** Consent MUST use the authorization-code flow with PKCE S256 and
a random single-use state that expires after ten minutes and is bound to the
starting vault, plugin and attachment. Requested scopes MUST be a non-empty
subset of the provider scopes for an admitted plugin; the host adds only its
identity scopes. The redirect URI MUST be the Server's public
`/plugin-oauth/callback`, which exchanges the code with the client secret and
verifier and identifies the account before saving it.

### Acceptance details

- Unknown providers, unadmitted plugins and unlisted scopes fail before a consent URL exists.
- A forged, reused or expired state fails without contacting the token endpoint.
- A provider error fails the attempt, and only the starting attachment can read its outcome.
- The callback page sends no referrer, allows only its own closing script and never contains tokens.

## SRV-OAUTH-003 — Sealed token custody

**Requirement.** Access and refresh tokens MUST be stored only in the control
database, sealed with AES-256-GCM under a key derived from the master key. The
associated data MUST bind each ciphertext to its vault, plugin and connection.
No HTTP response, log message or error MUST contain a token or the client
secret.

### Acceptance details

- Stored rows carry no plaintext token, and listed connections expose only id, provider, account, scopes and expiry.
- A row moved to another vault or plugin cannot be saved over the original scope or opened.
- Re-linking the same account in the same scope replaces its tokens and keeps the connection id.
- At most 16 accounts are linked per vault and plugin.

## SRV-OAUTH-004 — Fenced authenticated requests

**Requirement.** A plugin request MUST use https without URL credentials and
reach an origin admitted for the connection's provider. The host MUST own the
`authorization`, `cookie`, `proxy-authorization`, `host` and framing headers,
attach the access token and never follow redirects. It MUST refresh an access
token within one minute of expiry and once after a 401, persisting the
refreshed tokens. Responses MUST drop `set-cookie`.

### Acceptance details

- Other origins, plain http and credentialed URLs fail before any request is sent.
- Requests are bounded to 1 MiB and responses to 8 MiB.
- An expired refresh grant asks the user to link the account again.

## SRV-OAUTH-005 — Attachment-scoped HTTP surface

**Requirement.** `GET /api/v3/clients/{client}/plugin-oauth` MUST report
admitted plugins and providers, and `POST` MUST start consent, read an attempt,
list, fetch and disconnect for the attachment's vault and a named plugin.
Disconnecting MUST revoke the refresh token at the provider on a best-effort
basis and delete the stored row.

### Acceptance details

- Owner authentication is required for every route except the provider callback.
- Another vault or plugin cannot list, use or disconnect a connection.
- Unknown command fields are rejected.

## SRV-OAUTH-006 — Hosted renderer adapter

**Requirement.** The hosted renderer MUST offer a `PluginOAuthHost` only when
its attachment advertises plugin OAuth and the Server lists admitted plugins.
Consent MUST open the provider page in a popup and read completion from the
Server rather than from the popup. A closed lease or attachment MUST fence
later calls. App activation requires the App Profile and API releases that
forward `pluginOAuthHost`.

### Acceptance details

- Without the advertisement no OAuth request is made.
- A blocked popup or failed consent rejects `connect`, and the popup is closed after completion.
- Connection summaries are mapped to the Notes shape without token material.
