---
"@lapismd/lapis-server": minor
---

Workflows can start from plugin-contributed declarative triggers. A host
registers trigger declarations with `register_plugin_triggers`; the engine
validates them, watches their sidecar JSON files and raises typed occurrences for
`on: - plugin: { trigger, where? }`. `plugin-action` steps (`uses: plugin-action` or step-level) are accepted in
definitions but reported as unknown, because the server runs no plugin actions.
