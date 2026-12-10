# Hosted Terminal multiplexer dependency adoption

The Server consumer adopts published `@lapis-notes/lapis-plugin-terminal@0.4.0`
through a normal caret registry range. The release adds the optional
provider-neutral `TerminalMuxClient` contract (with optional session and window
renames) and the `terminal-mux` view, and no longer rewrites settings the host
already holds at startup; hosts that pass no `mux` client keep the 0.1 shell
behaviour.

This edge is a 0.x minor change, so the reviewed Terminal multiplexer
transition binds it to the exact base commit, intake policy, manifests,
lockfile and canonical chapters. The lockfile changes only the Terminal entry;
no transitive package is added.

The hosted wiring that passes a Rex mux client follows in a separate change.
Frozen installation, dependency intake and the unit suite remain the delivery
evidence.
