---
"@lapismd/lapis-server": patch
---

`lapis-app-core` now resolves a host's terminal launch policy for every new shell rather than once per client, through the new `Runtime::with_terminal_launch`, whose refusal fails only that launch. Native hosts such as desktop Lapis can re-read a user's shell setting each time. The hosted server's Bash profile and terminal behaviour are unchanged.
