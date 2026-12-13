---
"@lapismd/lapis-server": minor
---

Add a read-only `evaluate_condition` workflow command that evaluates one `when` condition against a sample scope under the engine's expression limits (4096-byte source, 10,000 steps, 50 ms). It answers a boolean or a typed `syntax`, `eval` or `limit` error, and a syntax error carries the byte offset where the source went wrong.
