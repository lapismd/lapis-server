# Hosted Design Core 0.16 dependency adoption

The Server consumer adopts published `@lapismd/design-core@0.16.0` with the
Notes release built against it: `@lapis-notes/api@0.11.0`,
`@lapis-notes/app-profile@0.5.0`, `@lapis-notes/ui@0.2.11`,
`@lapis-notes/workspace@0.4.18`, `@lapis-notes/file-explorer@0.2.13` and
`@lapis-notes/language-service@0.1.11`, all through normal caret registry
ranges. Design Core 0.15 and 0.16 are additive: a Transcript find bar,
FilterBuilder defaults, a Bottom Panel tab close button with the active tab's
highlight on the strip's divider, and grayscale font smoothing. API 0.11
shares Design Core, Mira, `bits-ui`, `@dnd-kit/*` and `yaml` with plugins
through the host-module catalogue; the host already depends on each of them.

Design Core, API and App Profile move by a 0.x minor, so the reviewed Design
Core 0.16 transition binds those three edges to the exact base commit, intake
policy, manifests, lockfile and canonical chapters. The other Notes packages
move by compatible patches. The lockfile replaces Design Core 0.14.0 and the
second UI copy with Design Core 0.16.0 and UI 0.2.11; no third-party package
is added.

Frozen installation, dependency intake, the web build and the unit suite
remain the delivery evidence.
