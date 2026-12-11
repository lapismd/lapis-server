# Hosted Terminal Rex hosts dependency adoption

The Server consumer adopts published `@lapis-notes/lapis-plugin-terminal@0.6.0`
through a normal caret registry range. The release streams mux panes that run
on another host when the provider gives them a stream, and adds the optional
Rex hosts capability with its settings section. Hosts whose mux client offers
no `hosts` capability keep the 0.4 behaviour.

This edge is a 0.x minor change, so the reviewed Terminal hosts transition
binds it to the exact base commit, intake policy, manifests, lockfile and
canonical chapters. The lockfile changes only the Terminal entry; no
transitive package is added.

Frozen installation, dependency intake and the unit suite remain the delivery
evidence.
