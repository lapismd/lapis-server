# Notes 0.13 dependency adoption

The Server consumer adopts published `@lapis-notes/api@0.13.0`,
`@lapis-notes/app-profile@0.5.2`, `@lapis-notes/file-explorer@0.2.15`,
`@lapis-notes/language-service@0.1.13` and `@lapis-notes/workspace@0.4.20`
through normal caret registry ranges. API 0.13.0 adds the plugin workflow
trigger registration port that the Server workflow engine implements; the other
four releases are compatible patches of the same cohort.

The API edge is a 0.x minor change, so the reviewed Notes 0.13 transition binds
all five edges to the exact base commit, intake policy, manifest, lockfile and
canonical chapters, and pins the full set of paths that change with the
adoption. The lockfile changes only the registry entries of these packages and
their resolved transitive coordinates.

Frozen installation, dependency intake and the unit suite remain the delivery
evidence.
