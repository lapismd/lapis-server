# Dependency toolchain

Version preparation MUST validate the pinned Node runtime and actual Changesets
plan before minting the repository-scoped App on canonical main. Only a nonempty
plan admits contents/pull-request writes; missing inputs MUST fail closed and
checkout MUST NOT persist credentials. Without release intent, the existing
GitHub release helper MUST retain `GH_TOKEN` for tag/release and image/CLI
dispatch. Changesets MUST NOT create GitHub releases directly. Main and `v*`
image publications MUST advance normal and slim `latest` aliases. SRV-GOV-001
native/image/specification/publication gates and parsed workflow checks remain required.

SRV-GOV-001/003 retain Node24, pnpm10.34.5 and Changesets3.0.3 for the actual
private Server version recipe. Only the validator override is reviewed as data;
all other workspace bytes and executable/configuration/formatter bindings remain
exact. The complete source-owned version command is requalified with Deno absent.
An empty actual release plan does not mint a version-PR App token, while existing
GitHub/tag/image/CLI authority and gates remain distinct. No npm package is
published by this private root, and this intake changes no product version.

One exact managed dependency Changeset may accompany a compatible patch only
when its YAML release map is empty. Nonempty, malformed, multiple or arbitrary
notes remain rejected; no product version intent is added.

Changesets version consumption with unchanged dependency facts MUST accept a
deleted managed note without reading its old path. Only an absent current file
may be skipped; all existing-file safety/format checks and actual dependency
intake note requirements remain strict. The version recipe, locks and false
private-root intent are unchanged.

Git and Jujutsu changed paths MUST use the same captured immutable parent as
prior input facts. Clean hosted Git checkouts MUST retain tracked managed-note
and unexpected-file scrutiny; one managed note stays bounded to8192 UTF-8 bytes
with an empty release map. This changes no source version or audit policy.

The private root carries no automatic product-release intent under the existing
coordinator policy. Core runtime updates therefore retain an empty managed note;
a genuine manually authored Server release remains governed by its unchanged
private-package Changesets configuration. No npm package is published. Registry
transitives must pass native frozen installation and all source audits/product
gates; unchanged first-party identities, metadata, peers and direct edges remain
immutable. Unavailable Profile/Tasks publication waits and production HIGH issue99
are not waived by this source capability.

One atomic source-reviewed Tasks0.1.1 to published0.2.1 transition MAY change
its devDependency range and registry peer metadata. The source-owned receipt
MUST match the immutable first parent, unchanged intake policy, exact before and
after manifest/workspace/lock bytes, canonical documents and complete changed
path set. Candidate input, actor identity and environment MUST NOT authorize it.
Reuse from another parent or any extra path, metadata, advisory setting or
unrelated dependency change MUST fail. Independent structural, registry,
unchanged-package, catalog/direct-edge and empty-note checks MUST still run.
This grants no coordinator minor/major capability; ordinary automated intake
remains compatible-forward-patch only. Both Tasks releases are Node/ESM and
Deno-free; unchanged root declarations/runtime ID do not waive host acceptance.

One exact source-reviewed addition admits the published
`@lapis-notes/lapis-plugin-terminal` 0.1.0 package as a normal runtime registry
dependency. Its one-use receipt binds the immutable parent, policy expansion,
manifest, lockfile, canonical chapters and complete changed-path set. This does
not grant generic dependency-addition authority; package qualification, hosted
acceptance and public-image delivery remain independent gates.

One exact source-reviewed Notes peer transition admits API 0.6.10 and UI 0.2.6
before ordinary compatible automation resumes. Its one-use receipt binds the
immutable parent, unchanged policy, manifest, registry lock, canonical chapters
and complete changed-path set. Only API's reviewed UI peer floor and removal of
the unused API 0.6.3 lock identity are normalized; unrelated first-party
metadata, edges and settings remain immutable. Workspace and Design Core stay
available as the genuine ordinary automation cohort, and no product release is
implied by this prerequisite.

One exact source-reviewed Notes cohort transition completes App Profile 0.2.8,
Search 0.1.15 and Source Editor 0.1.14 after API 0.6.11, UI 0.2.8 and Workspace
0.4.10 landed. Its one-use receipt binds the immutable first parent, unchanged
policy, complete manifest/workspace/lock bytes, canonical documents and changed
path set. Only that receipt may admit the selected packages' reviewed registry
metadata and edge evolution; unchanged first-party identities remain immutable,
and this grants no generic peer, metadata, minor or major-update capability.
Pull-request validation MUST compare candidate bytes with the event's immutable
base revision, not merely the candidate's preceding repair commit, so a
multi-commit branch cannot narrow the transition under review.

Hosted Terminal bundles Fontsource JetBrains Mono through Vite. Font changes preserve the registry-only toolchain contract; unpublished renderer/plugin qualification uses explicit ignored archives and never becomes a publishable source alias.

The OpenAPI scripts use the pinned Node runtime and Cargo lockfile to render the same Rust route catalog shipped by Server.

<!-- dependency-intake:server-registry:start -->

Current registry dependency coordinates; qualification remains separate.

<!-- prettier-ignore -->
| Manifest | Dependency | Range | Locked version |
| --- | --- | --- | --- |
| `package.json` (dependencies) | `@lapis-notes/api` | `^0.11.0` | `0.11.0` |
| `package.json` (dependencies) | `@lapis-notes/app-profile` | `^0.5.0` | `0.5.0` |
| `package.json` (dependencies) | `@lapis-notes/file-explorer` | `^0.2.13` | `0.2.13` |
| `package.json` (dependencies) | `@lapis-notes/history` | `^0.5.2` | `0.5.2` |
| `package.json` (dependencies) | `@lapis-notes/language-service` | `^0.1.11` | `0.1.11` |
| `package.json` (dependencies) | `@lapis-notes/lapis-plugin-terminal` | `^0.6.0` | `0.6.0` |
| `package.json` (dependencies) | `@lapis-notes/markdown` | `^0.3.3` | `0.3.3` |
| `package.json` (dependencies) | `@lapis-notes/search` | `^0.1.15` | `0.1.15` |
| `package.json` (dependencies) | `@lapis-notes/source-editor` | `^0.1.14` | `0.1.14` |
| `package.json` (dependencies) | `@lapis-notes/ui` | `^0.2.11` | `0.2.11` |
| `package.json` (dependencies) | `@lapis-notes/workspace` | `^0.4.18` | `0.4.18` |
| `package.json` (dependencies) | `@lapismd/design-core` | `^0.16.0` | `0.16.0` |
| `package.json` (dependencies) | `@lapismd/jj-history` | `~0.1.0` | `0.1.0` |
| `package.json` (dependencies) | `@lapismd/mira` | `~0.2.0` | `0.2.0` |
| `package.json` (devDependencies) | `@lapis-notes/lapis-plugin-tasks` | `^0.3.0` | `0.3.0` |
| `package.json` (devDependencies) | `@lapismd/spec-validator` | `0.2.1` | `0.2.1` |

Manifest, peer and integrity facts SHA256: `d1078a790250c28bae3dc0c22a4641e2c38c548d86b823b80d33852bb01ad2eb`.

<!-- dependency-intake:server-registry:end -->

The existing Server Vite build uses Vite PWA with its explicit Workbox Window
peer to emit the install manifest and prompt-controlled app-shell worker.
Neither dependency runs in the Rust container at runtime.

The Tasks 0.3.0 package contributes its MCP App via its published manifest.
Server resolves it through the frozen registry lock before staging its app.

The MCP Apps build packages the official SDK and existing Svelte views as
standalone documents outside the hosted Vite and PWA output.

Storybook build, development and interaction lanes prepare those same documents.

The qualified Server version command synchronizes the CLI Cargo manifest and lock entry after Changesets applies its release plan, before lockfile refresh and changelog formatting. The source-owned runtime receipt names that exact command; normal checks and archive jobs reject version drift.

The [reviewed background-service cohort](../../../records/2026-11-25-background-registry-adoption.md) adopts API0.6.15, Workspace0.4.11 and App Profile0.3.1. API permits the already-supported i18next26 peer; the source-bound receipt admits only these exact manifests, registry bytes and canonical documents. Native and hosted acceptance remain separate.

## Terminal plugin intake

Terminal plugin 0.1.1 carries its renderer runtime inside the published package,
so Server removes the obsolete `ghostty-web` optimizer input. Strict resolution,
both frozen dependency graphs and cold builds retain SRV-GOV-001/003 contracts.
Rex session and window renames need a Terminal release whose mux client declares
the optional `renameSession` and `renameWindow` methods.
Terminal 0.6.0 adds the optional Rex hosts capability and streams remote mux
panes; the [reviewed Terminal hosts transition](../../../records/2026-12-11-terminal-hosts-adoption.md)
admits only that edge.

## Design Core intake

Design Core 0.16.0 arrives with the Notes release built against it (API 0.11.0,
App Profile 0.5.0 and UI 0.2.11). The
[reviewed Design Core 0.16 transition](../../../records/2026-12-11-design-core-016-adoption.md)
admits only the Design Core, API and App Profile minor edges; every other
selected edge remains a compatible forward patch.
