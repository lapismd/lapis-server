---
"@lapismd/lapis-server": minor
---

The hosted Terminal can mirror a Rex Server on another machine through the local end of an operator-run SSH forward, set with `LAPIS_SERVER_REX_FORWARDED_SOCKET`. The forwarded socket must be private to the server's user, never falls back to a local Rex, and takes no vault `cwd`. Mux `status` now reports `location` and, once connected, the Rex `host_id`.
