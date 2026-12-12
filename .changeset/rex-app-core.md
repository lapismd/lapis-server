---
"@lapismd/lapis-server": patch
---

The Rex multiplexer service and owner-added Rex hosts now live in `lapis-app-core`'s public `services::rex` module, so desktop Lapis can mirror Rex without copying the server's implementation. The hosted server's Rex settings, routes and behaviour are unchanged.
