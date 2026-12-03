# Native bank batches and run history

Accepted source sync owns its account loop in the native service. A batch records
its source, times, account operation identities, count and terminal status. Each
completed account run retains its own raw and normalized transaction snapshot;
later refreshes cannot rewrite historical observations. Operation summaries omit
large transaction bodies and a separate version-bound endpoint pages run data.
Cold recovery marks running batches interrupted without replay. Old account runs
without snapshots remain explicitly unavailable.

The first focused build caught one test-fixture mutability error before tests
ran. The repaired exact target passes three cases. The admitted native service
suite passes thirteen cases, including a two-account batch that finishes after
its observer closes, cold run paging, foreign-run refusal and preserved existing
admission/custody guards. Full Core and strict Clippy pass on Omarchy source
`f034517b1b1e40a0871722d6cdccf21336af38c3`.

Canonical checks and final-head CI are pending. This does not establish Studio
routing, unattended scheduling, reviewed ledger imports or live-bank access.
