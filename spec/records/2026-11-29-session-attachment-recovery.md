# Same-tab ownership after session expiry

SRV-HST-028 and SRV-GOV-001 retain authenticated, captured-state recovery and
explicit offline-data consent. This change is a Server-owned host repair; it
changes no public SDK or native command contract.

The released-SDK combined source `0003010ca30a19f7d4c1789c36b32110789876f4`
passed the authenticated synthetic-bank journey and full unit tests, then its
first hosted group reported 12 passed / 1 failed. The 403 session-expiry body
could complete sign-in/sign-out while native shutdown refused retained editor
state. A separate diagnostic build, with only primary-error reporting added,
reproduced one shutdown refusal across six cold 401/403 cases (five passed).
Diagnostics and the original deadline/assertions remain unchanged.

The missing source boundary is ordinary same-tab ownership tracking. The
existing tracker persists only with offline consent, but reauthentication
reloads the page. Clean native editing intents can therefore lose their browser
owner and continue blocking shutdown. The narrow five-case source regression
fails all five before the fix on `dad017346aa8d6da988a362a64a77088ed2b0ea9`.
Its exact command is `pnpm exec vitest run --project unit
web/src/hosted/rust/browser-attachment.test.ts` in Docker context `omarchy`.

The repair uses tab-scoped session storage for identity metadata only and keeps
durable storage under the existing offline grant. It preserves account/vault
checks, live browser locks, versioned clean-state retirement and all dirty
claims. Exact unit/browser reruns and complete affected host/catalog lanes remain
pending. No successful final qualification or merge is claimed here.

The initial repair passed all five regression cases on `70189b1e`. Expanded
coverage passes seven cases and the full type/ownership/release-workflow check
on `26e672a9`. Its specification check refused one new prose paragraph inside
an atomic-bullet acceptance section. The contract is corrected to atomic
statements without changing its requirements or validator.

The next canonical attempt (`d5be7dae`) retained seven passing source cases
and check, but correctly rejected eight acceptance bullets where the governed
form permits two to four. The additional constraints now live in the normative
requirement body; the original four acceptance bullets are preserved.

The first unchanged six-case browser rerun still found one native shutdown
refusal (five passed) on `7adb6bee`; unit, check, specification, formatting and
build all passed. Further source review found that clearing cookies leaves the
old server session and its principal live for the five-minute idle lifetime.
A new authenticated principal cannot retire that live owner's editing intent;
the native guard is correct. The session-expiry fixture now explicitly revokes
the server session through the authenticated logout route before clearing
cookies, so its old attachment is actually retired. HTTP401/403, real heartbeat
time, sign-in/reopen, navigation and clean-shutdown assertions are preserved.
Dirty detached claims continue to require explicit native recovery. Same-tab
identity tracking supplies ownership for clean retirement after actual
revocation without enabling offline note storage. Fresh exact and full affected
browser runs remain required.

With actual session revocation, the original `hosted session expiry` selector
passes all six cold cases on `9ce225a14701b61fcbd3223482e5247702cfa281`
(`--repeat-each=3`), including the unchanged 15-second native shutdown guard.
The snapshot also passes the focused seven-case regression, full check,
specification, formatting, build and native server/CLI compilation. Three
additional revoked/detached/dirty-boundary unit cases bring focused coverage to
ten passing cases on `c4f57569a2aca969cf757896c02188552e42e799`.
The complete hosted/catalog run and final expanded source checks continue;
this checkpoint does not claim their completion.
