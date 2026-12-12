# Plugin trigger loop guard

A workflow can write the sidecar its own plugin trigger watches, for example a
command step that appends a reply to a comments file. These requirements keep
that from looping. They extend own-write attribution (SRV-WFL-019) and sidecar
observation (SRV-WFL-029) in [Declarative workflows](workflows.md); the Notes
contract is LN-PLUG-180.

## SRV-WFL-032 — Run-window attribution of sidecar changes

<a id="srv-wfl-032"></a>

**Requirement.** The vault runtime MUST attribute a sidecar change to every run that may write files and was in flight, or had ended less than the grace period earlier, when the change was first seen. A workflow MUST then treat the change as its own write under SRV-WFL-019, so it is ignored unless the trigger sets `include_own_writes`.

### Acceptance details

- Only runs with a `command` or `plugin-action` step open a window; the grace period is three observer polls.
- A run's own window wins over an exact content match, and overlapping windows of one workflow resolve to the deepest, so a chain never resets its depth.
- An opted-in trigger runs one level deeper per write and stops at the chain depth limit with a recorded skipped run.
- An external write during a file-writing run, or within its grace period, is attributed to that run (an accepted false negative); other workflows still run it one level deeper.

## SRV-WFL-033 — Plugin trigger start budget

<a id="srv-wfl-033"></a>

**Requirement.** The runtime MUST allow each workflow at most 20 plugin-triggered starts per trigger in any 60 seconds. It MUST refuse further occurrences and record exactly one skipped run for the window naming the rate limit.

### Acceptance details

- The budget counts occurrences that passed attribution and the trigger's `where` condition.
- Refused occurrences start nothing; the recorded run is the first refusal of the window.
- A refusal never disturbs another workflow or another trigger.

## Plugin actions

A plugin-action step runs inside a run, so the window of SRV-WFL-032 stays open from the run's start to its end and covers the action's claim to completion. The grace period covers renderer writes that land after completion, including an outcome recorded as unknown. A host broker needs no separate attribution.
