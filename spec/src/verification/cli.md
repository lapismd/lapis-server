# CLI verification

| ID          | Status      | Evidence                                                                                                                                                                                                                                                                            |
| ----------- | ----------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| SRV-CLI-001 | Partial     | [Source qualification](../../records/2026-11-14-bundled-cli.md): nine installer regressions and 25 complete CLI cases pass; [shell lease](../../records/2026-11-14-cli-shell-lease.md) also qualifies PATH-only cleanup; supported-platform packaged qualification remains pending. |
| SRV-CLI-002 | Partial     | Shared UI host ports, real plugin acceptance and bounded manifest validation pass; [UI 0.2.0 registry adoption](../../records/2026-11-15-cli-ui-registry-adoption.md) passes, while published-download acceptance remains pending.                                                  |
| SRV-CLI-003 | Partial     | [Final Linux x64 image](../../records/2026-11-14-cli-runtime-image-final.md) passes CLI PATH/help/version, held-lock cleanup, UID, read-only and existing service acceptance at 404,303,872 bytes; ARM64 image qualification remains pending.                                       |
| SRV-CLI-004 | Partial     | Four archive regressions and real Linux x64 extracted-archive install/execute/remove pass; multi-platform workflow/publication remain pending.                                                                                                                                      |
| SRV-CLI-005 | Implemented | [Source qualification](../../records/2026-12-02-cli-contexts.md) covers saved switching, explicit overrides, native writes and MCP startup.                                                                                                                                         |
| SRV-CLI-006 | Implemented | [Source qualification](../../records/2026-12-02-cli-contexts.md) covers concurrent updates, private persistence and credential isolation.                                                                                                                                           |

[Desktop connection reuse](../../records/2026-11-23-desktop-connection-reuse.md) qualifies source CLI and official MCP subprocess access only; bundled and native distribution remain pending.

[CLI version custody](../../records/2026-11-23-cli-release-version.md) qualifies
Changesets/Cargo identity and archive drift refusal; native Homebrew formula
acceptance remains a separately owned tap gate.
