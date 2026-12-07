# Hosted workflows dependency adoption

The Server consumer adopts published `@lapis-notes/api@0.10.0`,
`@lapis-notes/app-profile@0.4.0` and `@lapismd/design-core@0.14.0` through
normal caret registry ranges. The api release exports the
`native-workflows` admission port, and the app-profile release accepts a
`nativeWorkflows` session option that admits it for the hosted App. The
design-core minor is the peer those releases share.

These three edges are minor changes, so the reviewed workflows host transition
binds them to the exact base commit, intake policy, manifests, lockfile and
canonical chapters. File Explorer, Language Service and Workspace move by
compatible patches and still pass the ordinary patch rule.

The same change wires the hosted Rust vault client to the
`POST /api/v3/clients/{client}/workflows` route and admits it through the
session option. Focused host tests, frozen installation, dependency intake and
the hosted build remain the delivery evidence.
