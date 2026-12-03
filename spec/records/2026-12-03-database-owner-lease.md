# Database owner lease release

## Original failure

Main run `47093656862` fails the unchanged
`services::indexing::tasks::tests::cache::cold_same_byte_yaml12_intake_replaces_old_private_cache_identity`
at immediate cold reopen: `Application database already has an owner`.
The library reports 159 passes, one failure and one existing ignored test.
The fixture already awaits ordered runtime shutdown. Its YAML 1.2 byte,
configuration identity, projection, rescan and source-preservation assertions
remain unchanged.

## Owning source and exact regression

The database actor drops its Turso connection, database and lease before
publishing completion. Closing a descriptor alone can retain its `flock` when a
concurrently spawning child inherits the same open-file description. Core's
embedding cache already explicitly unlocks this kind of lease.

AppDatabase now owns the same release behavior through a private lease guard.
Store field drop order keeps Turso teardown before lease release; actor completion
still follows store destruction. Failed opens also release an acquired lease.
Nonblocking acquisition and genuine overlapping-owner `Busy` refusal remain.
No retry, sleep, deadline, assertion or quarantine changes are introduced.

The new `database_owner_lease` integration test keeps a duplicated descriptor
alive. A fresh descriptor must refuse acquisition while the owner is live and
succeed immediately after owner drop, while the duplicate remains valid.
With plain descriptor close it fails once with `WouldBlock`; explicit unlock
passes the same exact test. It compiles directly with Rust 1.99.0 and the standard
library as well as through Cargo.

```sh
rustc --edition=2024 --test crates/lapis-app-core/tests/database_owner_lease.rs -o /tmp/lapis-server-database-owner-lease
/tmp/lapis-server-database-owner-lease --exact completed_database_owner_releases_lock_despite_an_inherited_descriptor
```

## Qualification

The original exact cold-cache regression passes locally. The complete Core
library then passes 160 tests, zero failures and its one existing ignored case
under normal parallel execution. The five public `database_lifecycle` cases and
the new Cargo `database_owner_lease` target also pass (six total). Spec-first,
all specification checks, App ownership and source formatting pass. Strict
Core all-target Clippy is running locally; final-head hosted consumer checks
remain required before merge.
The source change follows SRV-HST-011 and SRV-SRV-004; canonical ownership,
verification and release rules remain unchanged. Successful source checks do not
establish a published image or Desktop acceptance.

Spec-validator 0.2.1 doctor and semantic QMD discovery pass under the installed
Node 26 native search runtime. The Node 24 search invocation reports the global
QMD native ABI mismatch; no global installation or local loader was changed.
The frozen project graph and hosted checks retain Node 24.

Actual local native commands use the retained idle Core build cache, one build
job and incremental compilation disabled:

```sh
cargo test --offline --locked -p lapis-app-core --lib services::indexing::tasks::tests::cache::cold_same_byte_yaml12_intake_replaces_old_private_cache_identity -- --exact
# Run the resulting lapis_app_core-cefc2ac29c589187 binary without a filter: 160 pass, one existing ignored.
cargo test --offline --locked -p lapis-app-core --test database_lifecycle --test database_owner_lease
```

The private-package patch Changeset records the image-release intent.
