---
"@lapismd/lapis-server": minor
---

Run workflow plugin actions against the server's native operations. Plugins register actions with `register_plugin_actions`; a `plugin-action` step renders its input as typed data, calls the resolved operation as an internal engine principal with a per-run grant, and records evidence without input values. The approval fingerprint now covers each action's operation, version and effect. Steps can read earlier results as `steps.<id>.output`, and `run.started_at` and `run.local_date` are available to templates and conditions.
