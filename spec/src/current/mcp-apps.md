# MCP Apps

The installation-owned bundle directory excludes mounted Server credential keys
and the persistent profile, including its shared native credential store.

The [background-job owner controls](background-jobs.md) share the authenticated
native vault command transport. MCP App grants retain their explicit operation
snapshots and approved domain operations. The catalog also mirrors the separate
[plugin-service lease contract](plugin-services.md). Its separate owner HTTP
endpoint and installation grants add no MCP authority.

The host bootstrap wires the [shared Rex service](rex.md#shared-rex-service)
from Core; Rex adds no MCP resource or tool.

## SRV-MCP-001 — Scoped application resources

**Requirement.** The hosted MCP adapter MUST register packaged, versioned
`ui://` resources for built-in tools and admitted native plugin operations.
Discovery and reads MUST require the existing MCP credential and recheck
provider admission. Tool results MUST retain their text and structured content.
The adapter MUST decline duplicate or unknown bindings.

Current per-request clients opt in through the MCP Apps MIME capability. Legacy
stateless HTTP clients can discover optional UI metadata. The stdio relay can
carry the metadata and resource contents. The Tasks plugin supplies its packaged view and operation binding through its
MCP App manifest. Server verifies each contribution against the installed native
operation catalog before advertising it. An installed plugin version without an
MCP App keeps its regular tool results. Signed archive reads appear as scoped tools without adding App resources. The single-file Svelte builds live
outside public static and PWA roots. They request no additional iframe
permissions or network origins. The external MCP host sandboxes the resources
and mediates tool calls.

### Acceptance details

- MCP Apps-capable clients discover the packaged resources for the tools permitted by their grant.
- Missing or revoked credentials cannot read bundles.
- Ordinary MCP clients retain the same tool results.
- The hosted Tasks MCP App fixture uses an enabled installation with official release proof.

## SRV-MCP-002 — Inline notes and Tasks

**Requirement.** The Notes view MUST render saved Markdown in Mira safe mode
with the Notes reading theme and refresh through `read_note`. The Tasks view
MUST render rows using the Tasks plugin’s planner component and use scoped existing
operations to read tasks, edit planned date, deadline and Inbox, and complete
open tasks with the existing Tasks controls and tracking prompt.

Tasks edits require a saved version and an invocation UUID. Completion uses
the user's local calendar date and the native journal, including recurrence
and daily-note behavior. The view reports success after a completed receipt.
It uses `tasks_inspect` after an uncertain completion and never resends a write.
Both views use white document surfaces in light mode and icon-only Refresh
controls with accessible labels. The note path uses a read-only breadcrumb and
the embedded preview omits Mira's trailing reading padding. The Tasks list
expands a row inline on double-click and opens the task's scoped controls in a
scrollable right-hand column through the detail button. The Tasks canvas
fills the compact stage with a single pane and lets readers scroll back to the
list. The right-hand Properties use the native Markdown component and expose
only the Inbox edit allowed by the grant. Storybook MUST render both packaged
views in a sandboxed external conversation fixture with AppBridge and sample
data. The conversation scroll region MUST be keyboard-focusable with a visible
focus indicator, and the stories MUST keep axe failures enabled in the desktop
and narrow projects.

SRV-MCP-002 acceptance MUST distinguish a completed source write from native
list-projection visibility. Before operating on a freshly scheduled list row,
the fixture MUST observe the expected planned date through `tasks_list`, then
use the existing Refresh control. Saved-version, conflict, row-edit, journal,
lost-response inspection and exactly-once completion assertions remain required.
This readiness boundary introduces no write replay or synchronous indexing
contract ([projection readiness](../../records/2026-11-29-mcp-task-projection-readiness.md)).

For local review of a plugin release candidate, build and pack the Tasks
package, extract the archive, then set `LAPIS_MCP_APP_PROVIDER_PACKAGE` to the
extracted package root when starting Server Storybook or building MCP Apps.
The tracked Server dependency still uses its registry range.

### Acceptance details

- The Notes view renders safe Markdown and refreshes the same saved note through MCP.
- Existing Tasks permissions and saved-version checks guard all writes.
- Recurring and tracked completion use the native journal.
- Inspection recovers a lost response without repeating the write.

## Hosted background controls

The [background-job contract](background-jobs.md) owns native HTTP grants,
opaque credential bindings and the synthetic-bank hosted acceptance. MCP Apps
retain their existing tool admission and transport authority when the same
host also runs a plugin job.

The specification catalog includes the native [bank record contract](beancount.md).
MCP operation admission continues under this chapter's existing grants and schemas.

The workflow service is enabled by its own `LAPIS_SERVER_WORKFLOWS` setting and is independent of the MCP Apps root; see [Declarative workflows](workflows.md).

Plugin OAuth is enabled by its own provider and credential-key settings and is independent of the MCP Apps root; see [Plugin OAuth](plugin-oauth.md).

Rex multiplexer mirroring is enabled by its own `LAPIS_SERVER_REX_SOCKET`, `LAPIS_SERVER_REX_COMMAND`, or `LAPIS_SERVER_REX_FORWARDED_SOCKET` setting and is independent of the MCP Apps root; see [Rex multiplexer mirroring](rex.md).

<!-- Unchanged contract for workflow plugin actions and conditions (SRV-WFL-032 to 045): the host binds its operation registry to workflows and the specification index gains a chapter; MCP Apps are unaffected; validation is `cargo test -p lapis-server --test workflows_http --locked`. -->
