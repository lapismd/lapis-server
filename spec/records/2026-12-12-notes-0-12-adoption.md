# Notes 0.12 dependency adoption

The Server consumer adopts published `@lapis-notes/api@0.12.0`,
`@lapis-notes/app-profile@0.5.1`, `@lapis-notes/file-explorer@0.2.14`,
`@lapis-notes/language-service@0.1.12` and `@lapis-notes/workspace@0.4.19`
through normal caret registry ranges. API 0.12.0 adds the workflow criteria
preview port that the hosted Workflows wiring consumes; the other four
releases are compatible patches of the same cohort.

The adoption lands atomically with the workflow protocol change: the API
port types and the generated protocol bindings must change together, so
neither can pass the type check alone.

The API edge is a 0.x minor change, so the reviewed Notes 0.12 transition binds
all five edges to the exact base commit, intake policy, manifest, lockfile and
canonical chapters, and pins the full set of paths that change with the
workflow protocol. The lockfile changes only the registry entries of these
packages and their resolved transitive coordinates.

Frozen installation, dependency intake and the unit suite remain the delivery
evidence.
