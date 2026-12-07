---
"@lapismd/lapis-server": minor
---

Add declarative vault workflows. `lapis-workflow-core` parses `.lapis/workflows/` definitions and runs approved command actions with confinement, timeout, cancellation and secret redaction. The server exposes `POST /api/v3/clients/{client}/workflows` and enables it only when the operator sets `LAPIS_SERVER_WORKFLOWS=1` with a data root.
