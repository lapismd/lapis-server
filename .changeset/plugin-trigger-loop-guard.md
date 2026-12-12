---
"@lapismd/lapis-server": patch
---

Bound plugin trigger loops: a sidecar change first seen while a file-writing workflow run is in flight, or shortly after, is attributed to that run, so a command step that writes its own trigger's sidecar no longer re-fires its workflow unless `include_own_writes` is set (then the chain stops at the depth limit). Each workflow and plugin trigger is also limited to 20 starts per minute, recorded as one skipped run.
