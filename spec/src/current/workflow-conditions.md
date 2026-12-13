# Workflow conditions

This chapter owns the read-only command that evaluates one workflow `when` condition without running a workflow. It extends [Declarative workflows](workflows.md) (SRV-WFL-014 and SRV-WFL-007) and reuses the engine's expression evaluator, so an editor sees exactly the result a run would produce.

## SRV-WFL-043 — Condition evaluation command

<a id="srv-wfl-043"></a>

**Requirement.** The protocol MUST provide an `evaluate_condition` workflow command taking a `source` and an optional `scope_sample` and answering a boolean value or a typed error. The command MUST start no run, need no approval and have no side effects. It MUST reject unknown fields.

### Acceptance details

- A sample may supply `event`, `vault`, `run` and `steps`, and every root left out reads as null.
- A condition that holds answers `ok` with true and one that does not answers `ok` with false.
- A sample larger than 64 KiB is an invalid request.
- TypeScript bindings and the OpenAPI document are generated and checked.

## SRV-WFL-044 — Condition error reporting

<a id="srv-wfl-044"></a>

**Requirement.** A condition that cannot produce a boolean MUST be answered as an `error` result with a kind of `syntax`, `eval` or `limit` and a message. A syntax error MUST carry the byte offset in the source where it was found. An evaluation or limit error MUST omit the offset.

### Acceptance details

- The offset counts bytes from the start of the source, so multi-byte characters advance it by their encoded length.
- A source that does not parse names the offending token, or the end of the input when it stops early.
- A condition that yields a value other than a boolean is an evaluation error.

## SRV-WFL-045 — Condition evaluation bounds

<a id="srv-wfl-045"></a>

**Requirement.** Every evaluation MUST run under the engine's expression limits with fresh budgets: a source of at most 4096 bytes, 10,000 steps and 50 milliseconds. A source over the size limit MUST be a syntax error at offset 4096. Evaluation MUST read only the supplied sample and never the filesystem, network, environment or secrets.

### Acceptance details

- A source of exactly 4096 bytes is evaluated and one byte more is refused.
- Exhausting the step budget or the time budget is a limit error.
- The limits are the same values a workflow run applies to its own conditions.
- A chain of operators that fills the whole source is evaluated on its own stack and never exhausts the caller's.
