---
"@lapismd/lapis-server": minor
---

Admit the native workflows port in the hosted web client. The notes session passes `client.workflows` to `@lapis-notes/app-profile` so the Workflows plugin can list, run, cancel, approve and read evidence over `POST /api/v3/clients/{client}/workflows`, and the first-party Lapis packages move to `@lapis-notes/api` 0.10 and `@lapis-notes/app-profile` 0.4.
