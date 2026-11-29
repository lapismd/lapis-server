# Installable plugin background jobs

The agreed initial delivery supports vault-only scheduled jobs in signed plugin
bundles on Desktop and Server. One designated installation runs each job. Desktop
keeps enabled work alive while its process runs, including after the last vault
window closes. Server work survives browser detach. Tasks ships an opt-in daily
overdue digest using its existing Review query.

## Completed v1 qualification

The native engine, private journals, installed discovery, scoped broker, guarded
writes, notification history and explicit runner handoff are implemented and
[source-qualified](../../records/2026-11-24-plugin-background-runtime.md).

Hosted controls, registry-only dependencies, Desktop native defaults and lifecycle,
and the signed released Tasks handler in both actual hosts are complete. The
[closure receipt](../../records/2026-11-26-background-job-verification-closure.md)
keeps source, consumer, package and deployed-registry evidence distinct.

## Remaining work

The [distribution receipt](../../records/2026-11-28-background-services-distribution.md)
qualifies the earlier Server2.10.0/CLI and Desktop rc.5 public bytes. Desktop's
actual notification permission and delivery are independently qualified by
[E-JOB-010](https://github.com/lapismd/lapis-desktop/blob/8f6ba65ccb3070362f5ac109c4fa6f60e4e69f51/spec/src/history/E-JOB-010.md).

Native scoped network, opaque custody and uncertain external-effect recovery are
implemented. [Released-cohort Server acceptance](../../records/2026-11-29-background-network-hosted.md)
passes. The feature PRs merged after green CI; the
[publication receipt](../../records/2026-11-29-background-network-public-image.md)
verifies both image architectures and actual AMD64 public-image startup, Mods,
shutdown and size. The [post-intake image](../../records/2026-11-29-background-network-final-image.md)
qualifies source52fb9fcc with published API0.6.20, both architecture manifests
and actual AMD64 runtime acceptance. Desktop owns its independent catalog and
final merge gates. The
Beancount provider/project/ledger boundary remains separate: stored bank keys
never enter the guest, and reviewed revision-checked ledger imports remain in
the owning service. Synthetic provider success is not live-bank readiness.

Job declarations are disabled until the owner approves a runner and its grants.
Interval, daily and manual invocations share one run admission boundary. A job
has at most one active run. Pending writes after process loss require inspection
before another invocation. Run records retain bounded history and actionable
failure status.

The plan defaults are explicit runner handoff, permission-scoped note-property
writes and optional local Desktop notifications. Outbound HTTPS and opaque credentials
use the scoped native extension described above. Push delivery, event triggers, long-lived
subscriptions and execution after Desktop Quit remain future work.
