---
"@lapismd/lapis-server": patch
---

Add native-only plugin service registration, bounded protocol messages and
attachment-scoped observer leases. Native grants independently admit handlers;
counted work survives observer retirement while late replies are fenced.
Bank handler registration and host activation remain separate integration work.
