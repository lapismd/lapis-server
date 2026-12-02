# Native plugin services

Server native bank calls use the existing owner authentication and admitted
vault attachment. They are disabled by default. To enable Beancount service
registration, set `LAPIS_SERVER_SERVICE_PLUGINS=beancount` and
`LAPIS_SERVER_CREDENTIAL_PLUGINS=beancount` with `LAPIS_SERVER_DATA_ROOT` and
[shared credential custody](repository-credentials.md). Keep the existing
installation key; do not create a bank-specific master key.

Service grants and credential grants are independent. Missing or locked shared
custody refuses bank requests. Install and enable the verified Beancount plugin
in the selected vault, declare `plugin:services`, and admit the vault as trusted
outside safe mode. The native handler verifies its installation and ledger
capability on every operation.

An attachment advertising `x-lapis-plugin-services: 1` supports owner-authenticated
GET and POST on `/api/v3/clients/{client}/plugin-services`. GET lists approved
plugin identities; POST accepts the generated native open/call/close protocol.
Replies are `no-store`. A lease belongs to its attachment; closing or detaching
fences late replies without replaying accepted effects.

Version-one `beancount` operations are `credential.status`, `credential.set`,
`connection.configure`, `accounts.discover`, `account.sync` and `snapshot.page`.
Inputs include `project: {id, entry}`. Credentials return only configured status;
observations page connections, transactions and operations with a version-bound
cursor. Provider IO uses the installed Lunch Flow module and shared bounded
network broker. Requests cannot choose modules, transports or custody scopes.

This endpoint does not itself activate Studio's adapter, scheduled refresh or
reviewed ledger imports. These remain separate application integration gates.
Live bank qualification requires the installed provider and explicit test
credentials; source synthetic tests do not establish a live-bank result.
