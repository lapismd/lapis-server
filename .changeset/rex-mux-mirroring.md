---
"@lapismd/lapis-server": minor
---

Add optional Rex multiplexer mirroring for the hosted Terminal. Setting `LAPIS_SERVER_REX_SOCKET` to an absolute Rex Server socket path enables client-scoped mux commands at `/api/v3/clients/{client}/terminal/mux`, Rex pane output and view-event streams. Rex is off by default, runs as the server's OS user and is offered only under the single-user model.
