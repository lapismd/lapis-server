# CLI contexts source qualification

SRV-CLI-005 and SRV-CLI-006 cover named context selection, persistence and
credential isolation in the compiled CLI.

- The exact test `cargo test -p lapis-cli --test reads --locked contexts::switching_contexts_selects_the_saved_host_and_vault -- --exact` failed once before implementation because `context set` was unavailable. It passes with the feature.
- Five context cases cover two independent hosts and vaults, byte-exact reads,
  native plugin writes, SDK stdio MCP startup, offline context management and
  installation status, the approved Desktop default, and credential isolation.
- The concurrent setup case exposed a macOS lock-file creation race. Exclusive
  creation with a separate existing-file open repaired that case.
- `cargo test -p lapis-cli --locked` passed 36 cases, including the existing CLI
  installation, MCP, credential and output regressions.

The fixtures exercise the compiled CLI, real loopback HTTP and MCP, and isolated
configuration directories. Distribution is tracked through the Server release.
