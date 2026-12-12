# Hosted Terminal program status dependency adoption

The Server consumer adopts published `@lapis-notes/lapis-plugin-terminal@0.7.0`
through a normal caret registry range. The release shows each Rex terminal's
application icon and its optional OSC 7501 program status on pane headers,
window tabs and session navigation. Every new mux field is optional, so a
Server that reports no program keeps the generic terminal icon and shows no
activity.

This edge is a 0.x minor change, so the reviewed Terminal programs transition
binds it to the exact base commit, intake policy, manifests, lockfile and
canonical chapters. The lockfile changes only the Terminal entry; no
transitive package is added.

Frozen installation, dependency intake and the unit suite remain the delivery
evidence.
