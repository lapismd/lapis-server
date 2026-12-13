# Notes 0.15 dependency adoption

The Server consumer adopts published `@lapis-notes/api@0.15.0`,
`@lapis-notes/app-profile@0.5.4`, `@lapis-notes/file-explorer@0.2.17`,
`@lapis-notes/language-service@0.1.15` and `@lapis-notes/workspace@0.4.22`
through normal caret registry ranges. API 0.15.0 adds the plugin workflow
action registration port and the `plugin_actions` workflow value that the
Server workflow engine implements; the other four releases are compatible
patches of the same cohort. API 0.14.0 is published but not consumed, so the
transition is the single 0.13.0 to 0.15.0 edge.

The API edge is a 0.x minor change, so the reviewed Notes 0.15 transition binds
all five edges to the exact base commit, intake policy, manifest, lockfile and
canonical chapters, and pins the full set of paths that change with the
adoption. The lockfile changes only the registry entries of these packages and
their resolved transitive coordinates.

Frozen installation, dependency intake and the unit suite remain the delivery
evidence.
