# Workflow plugin actions

This chapter owns plugin-contributed workflow actions that run server-native
operations. It extends [Declarative workflows](workflows.md) (SRV-WFL-031); the
operation contract is owned by [Plugin operations](plugin-operations.md) and the
action manifest by the Notes specification (LN-PLUG-182).

## SRV-WFL-034 — Plugin action registration

<a id="srv-wfl-032"></a>

**Requirement.** The protocol MUST provide `register_plugin_actions`, which replaces the vault's whole set of plugin actions and is answered `done`, and `plugin_actions`, which lists the accepted set. The engine MUST validate every declaration again, persist the submitted set in host storage and resolve each against the host's native operations. A declaration that fails MUST be refused with a reason, never dropped.

### Acceptance details

- A declaration names `plugin_id`, `id` as `namespace.name` owned by that plugin, an `operation` id, a title, an optional description and at most 16 inputs, and unknown keys are rejected.
- A plugin may declare 16 actions and a vault 256, and an id declared by two plugins is refused for both.
- The named operation of the same plugin must exist in the host's registry with every declared input present and typed compatibly, and every schema-required property declared required.
- A host without native operations refuses every declaration with a stated reason, and the submitted set survives a restart.

## SRV-WFL-035 — Plugin action definition validation

<a id="srv-wfl-033"></a>

**Requirement.** A workflow step that names a plugin action MUST be a definition problem unless the action is accepted. The problem MUST name the step and the action and give the refusal reason when there is one. A literal input MUST name a declared input, supply every required input and have the declared type.

### Acceptance details

- An input whose value is a string containing `${{` is accepted and its type is checked when the step runs.
- Unknown input names, missing required literal inputs and literals of the wrong type are each reported with the step id.
- The same checks apply to `uses: plugin-action` and to the step-level `plugin-action` map.

## SRV-WFL-036 — Plugin action execution

<a id="srv-wfl-034"></a>

**Requirement.** A `plugin-action` step MUST render its input with the template engine as data, coerce it to the declared types and invoke the resolved native operation in the vault. Rendered values MUST never be expanded again, and a string for a number or boolean MUST parse strictly or fail the step.

### Acceptance details

- A template that is the whole value yields a typed JSON value, and mixed text yields a string.
- The call uses a fresh request id per attempt, the operation's current descriptor version and the operation protocol major.
- The blocking call runs on a blocking worker, so the run still observes cancellation and the step timeout, which defaults to 300 seconds.
- The step needs no renderer, runs one action at a time per run, and the concurrent run limit still applies.

## SRV-WFL-037 — Plugin action authority and evidence

<a id="srv-wfl-035"></a>

**Requirement.** A plugin action MUST run as an internal engine principal with a grant snapshot of only the permissions of the operations the workflow's actions name, computed when the run starts. The approval fingerprint MUST include each action's resolved operation id, descriptor version and effect, so a contract change withdraws approval. Evidence MUST never contain input values.

### Acceptance details

- The principal is one vault client attached on first use and released when the vault's workflows stop.
- A step is refused with a stated reason when the registry, vault or provider no longer admits the operation.
- Start and finish notes record action id, plugin, operation, version, effect, duration and the grant snapshot digest.
- The result is cut at 8 KiB and redacted before it is recorded; logs name input keys only.

## SRV-WFL-038 — Plugin action failure semantics

<a id="srv-wfl-036"></a>

**Requirement.** A failed attempt MUST follow the step's `retry` unless its operation is a write that reported a committed or unknown effect. That attempt MUST NOT be retried even when `retry` is configured, and the reason MUST be recorded. A cancelled or timed-out write MUST be recorded as having an unknown effect.

### Acceptance details

- A failure that reports the effect as not started follows `retry`, for read and write operations alike.
- A read-only operation failure follows `retry` whatever effect it reports.
- Cancellation ends the step cancelled and a timeout ends it failed as timed out.
- Every failure message is redacted and carries the content error code.

## SRV-WFL-039 — Step outputs

<a id="srv-wfl-037"></a>

**Requirement.** Expressions and templates MAY read `steps.<action id>.output`, the JSON value an earlier completed plugin-action step of the same run returned. A step that has not run, failed or returned nothing MUST read as null. Outputs MUST be held in memory for the run only and MUST NOT be exported to a command's environment.

### Acceptance details

- A value larger than 8 KiB is replaced by its JSON text cut at 8 KiB.
- A template that is the whole value keeps the output's JSON type; mixed text yields a string.
- The fingerprint covers the template text and is unaffected by output values.
- The result recorded in evidence is redacted and cut independently of this value.

## SRV-WFL-040 — Run clock

<a id="srv-wfl-038"></a>

**Requirement.** The `run` scope MUST provide `run.started_at`, the run's start time as an RFC3339 UTC string, and `run.local_date`, that instant as `YYYY-MM-DD` in the engine's configured time zone. Both MUST come from the host clock and zone and stay fixed for the whole run.

### Acceptance details

- The zone is the operator-configured default zone, never a definition value.
- A run that starts late in the evening UTC reports the next local date in a zone ahead of UTC.

## SRV-WFL-041 — Plugin action availability

<a id="srv-wfl-041"></a>

**Requirement.** A plugin action MUST run only while its plugin is installed and enabled in the vault, and registration MUST NOT check this. Registration answers `done` either way, so a missing plugin surfaces when a step runs. The failed step MUST be unavailable with an effect of not started, and its message MUST say the plugin must be installed and enabled in the vault.

### Acceptance details

- Installed means `.lapis/installed-plugins.json` lists the plugin with matching file hashes and its manifest sits under `.lapis/plugins/<id>/`.
- Enabled means `.lapis/community-plugins.json` names the plugin.
- The enabled manifest must declare the operation in `lapis.contributes.operations` with the same id and version.

## SRV-WFL-042 — Step output shape

<a id="srv-wfl-042"></a>

**Requirement.** `steps.<action id>.output` MUST be the operation's own output value, with no wrapper added by the engine. A field of that value is read by appending its name, and a nested field by appending each name in turn.

### Acceptance details

- An operation that returns a snapshot and a task, such as the Tasks get operation, exposes its version through `steps.get.output.snapshot.version` for a step named get.
- A template that reads `steps.get.output.version` from that operation gets null.
- A step that has not completed reads as null at every depth.
