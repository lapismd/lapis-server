# Clean and dirty reload acceptance

The completed first hosted group passes 13/13 after the session-expiry repair.
The next native browser group reports 15 passed, two existing skips and one
failure on source `9ce225a14701b61fcbd3223482e5247702cfa281`: the authenticated
reload test expects DELETE of the former clean client to return204, but the new
same-tab recovery has already retired that client and correctly returns403.
Logs and the failed trace are retained in the session-tab-browser-revoked run.

SRV-HST-028 requires automatic retirement of verified clean claims and protection
of dirty claims. The clean reload case now asserts the old client is unavailable
and no unresolved editing problem remains. A separate case creates a real native
dirty intent through the admitted command port, explicitly detaches its own
client, reloads and retains every existing saved-file review and explicit
claim-discard assertion. It writes no note bytes and bypasses no native guard.

The original exact selector, the new dirty case and complete affected browser
and source suites remain pending. The earlier session-recovery checkpoint is
immutable and remains failed-attempt/partial-qualification history.

The exact original `authenticated reload` selector and new dirty case pass
2/2 on `dd0b6214b6d1c5fffb2adbd34b06fdad80d2e526` in Omarchy (16.9 seconds).
The same immutable snapshot passes ten ownership unit cases, full check,
specification, formatting, build and native server/CLI compilation. Complete
unit, hosted and catalog suites continue on that snapshot; final CI remains
required. The native dirty claim, saved note bytes and all review/discard
assertions remain enforced.
