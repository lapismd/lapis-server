# Native bank connection presentation

Bank records retain optional bounded presentation alongside active connection
settings. Presentation names only Lunch Flow; transport and credential fields
refuse. Native execution receives only the separately validated account mapping
and sync-window settings. Connection-list replacement is atomic and compares the
caller's observed record version; removal preserves transactions, checkpoints and
receipts. Cold reads preserve the optional data and legacy connections remain
readable without it.

Omarchy passes four focused persistence cases and all eleven admitted native
bank-service cases, including the new whole-list replacement journey. An initial
service case used the untrusted fixture and correctly refused before mutation;
it now uses the trusted fixture, verifies that configuration never accesses
custody, and retains all existing trust refusal cases. Full Core tests and strict
Clippy pass. The first wide specification run caught a verification row separated
from its Markdown table; that row is now part of the governed table. Protocol,
final specification and hosted CI qualification remain required.

This feature persists inert plugin-owned rules and display data; it does not
implement rule evaluation, reviewed ledger writes, scheduling or live banks.
