# Rex verification

Evidence for the Rex multiplexer requirements in the [Rex chapter](../current/rex.md).

<!-- prettier-ignore -->
| ID | Status | Evidence |
| --- | --- | --- |
| SRV-HST-029 | In progress | `crates/lapis-server/tests/rex.rs` covers disabled-by-default status, owner admission, dual-session admission for window moves, per-client session tracking, stream scoping and release on detach against the `rex-client` fake server, and a forwarded Rex behind `rex-client`'s `UnixForward` (`a_forwarded_rex_is_mirrored_through_its_socket`, `a_forwarded_rex_takes_no_working_directory`, `a_local_rex_reports_its_location`); `lapis-app-core`'s `services::rex::tests` covers the forwarded-setting exclusivity, explicit connection values refusing relative paths, the settings mapping to those values, and a refused socket reading as unavailable. Live Rex (local and over an SSH forward) and hosted UI acceptance are pending. |
| SRV-HST-030 | In progress | `crates/lapis-server/tests/rex_hosts.rs` covers host custody, trust, problem codes and mirroring a fake Rex through an embedded test SSH server with `host`-addressed mux commands. Live SSH to a machine running Rex, and the Terminal plugin's host UI, are pending. |
| SRV-HST-031 | Implemented | `crates/lapis-server/tests/rex.rs` `terminal_programs_reach_the_holding_client` covers the program in the attach view and a pane program event reaching only the holding client against the `rex-client` fake server; `crates/lapis-server/tests/rex_live.rs` (`REX_LIVE=1`) carries a real shell's OSC 7501 report from Rex Server 1.0.1 through the HTTP event stream and view. |

Forwarded status before and after attach verifies lazy capability discovery.
