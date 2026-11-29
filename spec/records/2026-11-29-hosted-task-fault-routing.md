# Hosted Task fault-routing lifetime

SRV-GOV-002 retains the original interrupted Task identity, actual native
completion, concurrent App settings write, original-client release before new
admission, exactly one native submit, zero retry and guarded cleanup assertions.
No production code, public API, native engine or deadline changes.

Before: exact SDK head `31b8af6d1b04b9bd09913f62669d92f72a8db17f`, workflow
46225380077, job 141229386097 reports 14 Tasks cases passed and one failed:
`another App saving ordinary settings preserves interrupted native Task references`.
Guarded logout never reaches the login form; owned cleanup retains that original
error and reports later cleanup failures independently. The full failure log,
trace and attachments remain preserved.

The trace records `setNetworkInterceptionPatterns` with an empty pattern list
at 267947.079 ms. A native `getProjectionRow(tasks/task, Hosted.md)` database
fetch starts at 267949 ms and never receives a response before teardown. The
fixture removes its only route while its App still owns live native requests.
The stable routing boundary is the owning App/page teardown, not the receipt
of the injected failure.

The fixture now injects one accepted submit-response loss and retains an inert
passthrough route until page-context teardown. It asserts that injection ran;
all original response-loss, concurrent-settings, recovery, no-replay, native
client-release and cleanup checks remain unchanged. No production workaround,
retry, assertion relaxation or new skip is introduced.

Bounded owned-App phase tracing passed three diagnostic repetitions; a further
ten-repetition diagnostic is retained separately. Such modified diagnostics are
not final acceptance. All temporary host/fixture instrumentation is removed
before the unmodified-product acceptance runs recorded below. Complete hosted
Tasks and exact-head pull-request checks remain independent merge gates.

Unmodified-product qualification on registry SDK0.6.18 source
`6a656a89d4069c0d4d19632a507993e533ee6831` passes the exact original case
20/20 with zero retries or skips (11.5 minutes). Full check, specification,
formatting, build, server/CLI compilation and unit tests pass. The diagnostic
phases also pass 3/3 and 10/10, and remain diagnostic evidence only. The final
fixture change contains no host/runtime instrumentation. Source on the current
main SDK cohort and final exact-head hosted checks remain separate gates.

Main-cohort source `69bad8e7298b5e50adaba31402b888657c6b8c87`, directly
based on merged main `291d2d7105bf824b8674b2488408beb345f14a35`, passes
three additional cold repetitions with zero retries or skips (1.7 minutes).
Frozen registry install, check, specification, formatting, build and server/CLI
compilation pass. The earlier SDK-cohort unit lane reports 256 passed, zero
failed across 44 files; governance checks remain independently recorded.
Main-cohort unit tests also pass: 256 tests across 44 files. All selected
commands in the Omarchy worker finish successfully; complete hosted Tasks CI
remains required before merging this fixture prerequisite.
