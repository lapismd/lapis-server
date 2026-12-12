---
"@lapismd/lapis-server": minor
---

Workflows now start from note events, schedules and metadata queries. A vault-owned dispatcher classifies index changes into create, modify, delete and rename events, ignores a run's own writes, and evaluates `matches` criteria through new read-only `notes`, `note_properties`, `note_tags` and `note_links` SQL views. The delay, webhook and set-metadata executors are registered, and a `criteria_preview` command previews filters or SQL. Operators configure webhooks with `LAPIS_SERVER_WORKFLOW_WEBHOOK_HOSTS` and `LAPIS_SERVER_WORKFLOW_WEBHOOK_ALLOW_PRIVATE`, and the default cron zone with `LAPIS_SERVER_WORKFLOW_TIMEZONE`.
