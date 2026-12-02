# Native plugin service registry

Requirements: SRV-PSVC-001 through SRV-PSVC-003.

The pre-implementation Omarchy target `cargo test --locked -p lapis-app-core
--test plugin_services` failed compilation with 12 unresolved service-contract
errors. After implementation, the same target passes all five cases, covering
native grant denial, foreign attachments, closed and detached leases, late
replies, retained counted work, registration and bounded JSON/wire validation.

Full Core passes 731 tests with 10 existing ignored tests; strict Clippy and
generated protocol checks pass. Initial canonical validation required explicit
acceptance details in the new chapter; that source correction is retained and
canonical checks are being rerun. No HTTP/Tauri route or bank handler is activated by this slice. Source
qualification does not prove installed-plugin or live bank acceptance.
