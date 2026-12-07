---
"@lapismd/lapis-server": minor
---

Add a Server-run OAuth host for plugins. With the browser authentication profile, a credential key and a confidential Google web client (`LAPIS_SERVER_GOOGLE_OAUTH_CLIENT_ID` plus `LAPIS_SERVER_GOOGLE_OAUTH_CLIENT_SECRET_FILE`), admitted plugins (`LAPIS_SERVER_OAUTH_PLUGINS`, default `contacts`) can link Google accounts through `/plugin-oauth/callback`. Tokens are sealed in the control database and only attached to fenced People API requests made through `/api/v3/clients/{client}/plugin-oauth`.
