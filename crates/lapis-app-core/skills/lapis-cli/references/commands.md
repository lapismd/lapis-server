# Lapis CLI commands and discovery

Read this for command selection, output handling and contributed operation help.
This is Lapis's content-host client, not the Obsidian CLI. Commands and flags
are conventional argv tokens, not key=value fields.

## Local grammar and host discovery

```sh
lapis --help
lapis --version
lapis help
lapis help skills install
lapis help -k skills
```

With no selected vault, help shows bundled reference material when available.
Use the selected context or pass `--vault` to discover commands admitted for
that vault and credential. Use capabilities and vault list to find the host
and vault to target:

```sh
lapis --target https://notes.example.com --token-file /protected/lapis-credential --json capabilities
lapis --target https://notes.example.com --token-file /protected/lapis-credential --json vault list --limit 50
```

Choose the admitted vault UUID from discovery. Do not infer a vault from the
working directory or a similarly named directory. In the examples below,
vault_id and cursor mean values obtained from the selected host, not credentials.

```sh
lapis --target https://notes.example.com --token-file /protected/lapis-credential --json note list --vault "$vault_id" --directory "Projects" --limit 100
lapis --target https://notes.example.com --token-file /protected/lapis-credential --json note list --vault "$vault_id" --limit 100 --cursor "$cursor"
lapis --target https://notes.example.com --token-file /protected/lapis-credential note read --vault "$vault_id" --path "Projects/Plan.md"
```

List limits are 1–100, default 50. Follow an opaque next_cursor to obtain later
pages; do not manufacture it. Ordinary note read writes the saved note text to
stdout. --json writes the stable reply envelope; inspect outcome and its value
rather than parsing human-readable rows. Diagnostics and continuation hints use
stderr. A dirty renderer buffer is not necessarily the same as the saved note.

## Plugin operations

The shared operation registry supplies namespaced operations, typed inputs,
permission requirements, help and examples. Use the selected context or run
`lapis help <namespace> <operation> --vault <uuid>` to inspect the live contract.
Invocation rechecks current host admission.
Put --target, credential and --json flags before contributed commands. Treat JSON
arguments/input files as data and use the advertised input format, not shell eval.

Official archives can contribute read-only commands under the `plugins:read`
scope. Reapprove the selected vault when an installed update changes a command
or its module. Discover the available command names with `lapis help --vault <uuid>`.

Read [skill management](skill-management.md) for the packaged skills operations.
Do not invent Obsidian commands or assume a newly installed plugin grants an
existing credential more permissions.

## Search and frontmatter

Use a grant with `notes:read` to search saved Markdown or inspect its YAML
properties. Search uses the vault's local Search settings. Auto reports the
mode it applied. Explicit semantic and hybrid modes require ready embeddings.

```sh
lapis --target https://notes.example.com --token-file /protected/lapis-credential --json notes search --vault "$vault_id" --query "release checklist" --mode auto
lapis --target https://notes.example.com --token-file /protected/lapis-credential --json notes frontmatter-get --vault "$vault_id" --path "Projects/Plan.md"
```

With `notes:write`, use `notes frontmatter-patch` with `--path`, `--if-version`
and a JSON input file containing `set` and/or `remove`. A value of `null`
sets YAML null. Put a key in `remove` to delete it. A stale version requires
a fresh read. Newly added operations require a fresh grant.

## Saved Markdown writes

A credential approved for `notes:write` can create a note at an unused path
or replace a saved note at the exact version returned by `note read --json`.
The same operations appear as `notes_create` and `notes_replace` in MCP.
Provide a JSON input file with `path` and `text`, and include
`expected_version` for replacement.

```sh
lapis --target https://notes.example.com --token-file /protected/lapis-credential notes create --vault "$vault_id" --input-file create.json
lapis --target https://notes.example.com --token-file /protected/lapis-credential notes replace --vault "$vault_id" --input-file replace.json
```

The shared native writer refuses dirty editors, hidden paths, stale versions
and creation collisions. If a response is lost, reread the saved note before
retrying so an uncertain write does not overwrite newer work.

## Error outcomes

| Exit | Meaning |
| --- | --- |
| 0 | Command completed successfully |
| 2 | Invalid request/arguments |
| 3 | Missing, invalid or expired credential |
| 4 | Conflict or already exists; refresh state first |
| 5 | Not found |
| 6 | Permission denied |
| 7 | Busy or unavailable |
| 8 | Protocol mismatch |
| 9 | Size limit exceeded |
| 10 | Unsupported operation or credential flow |
| 11 | Outcome unknown |

A successful command can still return per-skill skipped results. Inspect that
result separately from process failure. Never automatically replay a mutation
whose outcome is unknown. Use the returned request/invocation identity and the
host's advertised inspection facilities; do not invent a retry/status command.
