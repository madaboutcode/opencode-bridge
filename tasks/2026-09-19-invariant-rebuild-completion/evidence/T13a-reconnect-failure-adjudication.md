# T13a — Reconnect failure adjudication

## 1. Server contract

**Answer: undocumented.** Nothing recorded in this repository says whether one
session's message endpoint may remain failed while `GET /api/session` and the
global event stream remain healthy. In particular, nothing promises that those
three surfaces share a failure domain, and nothing promises that a selective
message failure eventually recovers.

The bridge spec documents only the successful endpoint shapes:

> `GET /api/session/{id}/message` → `{"data":[{...user...},{...assistant...}]}`.
>
> — `SPEC.md:59`

and

> `GET /api/event` → SSE (`text/event-stream`). ONE global stream for ALL
> sessions.
>
> — `SPEC.md:50-52`

It separately records only that `GET /api/session` lists sessions:

> `GET /api/session` → list sessions. `GET /api/health` → liveness.
>
> — `SPEC.md:65-66`

The dashboard spec describes the adapter's handling of failed responses, not a
server availability guarantee:

> A failed, malformed, or superseded response changes nothing and emits no
> snapshot or gone message.
>
> — `docs/specs/dashboard/client.md` R4, lines 452-457

and:

> a failed/omitted dependent fetch preserves existing content
>
> — `docs/specs/dashboard/client.md` R4, lines 466-468

The client crate likewise records only successful observations: the latest-message
request was “verified live … to return exactly one message and to honor the same
ordering” (`crates/opencode-client/src/opencode.rs:760-767`), and the repository's
wire spike says “Observed 12 messages in sampled parent session”
(`tasks/spikes/2026-09-01-session-shape.md:79-82`). Neither is evidence about
selective persistent failure.

Thus documentation neither permits nor excludes the scenario. The absence of a
documented guarantee must not be converted into an “endpoint recovers”
assumption. This is **not** evidence that persistent failure is in contract; it
is evidence that the contract does not decide.

## 2. Actual landed behavior

The reconnect entry point is `run_sse_loop`. After an established stream ends,
`reconnecting` remains true (`crates/dashboard/src/opencode/mod.rs:470-475`); on
the next loop it awaits `run_reconnect_resync`
(`crates/dashboard/src/opencode/mod.rs:443-451`). The only call to
`client.events()` that opens the replacement global SSE subscription is later in
the same loop (`crates/dashboard/src/opencode/mod.rs:466-469`). A `Retry` sleeps,
increases backoff, and `continue`s before that call
(`crates/dashboard/src/opencode/mod.rs:452-462`). Therefore resync and replacement
subscription are serial, and a retry withholds the one global subscription used
by every session.

`run_reconnect_resync` first lists sessions, then serially calls
`resync_message_fetch` for every listed session
(`crates/dashboard/src/opencode/mod.rs:535-561`). That helper first requests
`GET /session/{id}/message?limit=1`; only when that probe proves terminal does it
request full history (`crates/dashboard/src/opencode/mod.rs:595-605`,
`crates/opencode-client/src/opencode.rs:760-783`). Consequently “message-history
failure” in the reports actually covers either the newest-message probe or the
subsequent full-history request to the same per-session endpoint.

Any one such error immediately returns `ReconnectResync::Retry`
(`crates/dashboard/src/opencode/mod.rs:550-558`). The runtime lock and all mapper
commits occur only after every listed session's message fetch has succeeded
(`crates/dashboard/src/opencode/mod.rs:563-587`). Successful results fetched for
other sessions in that attempt are therefore discarded without publication.
There is no per-session skip or per-session retry lane.

The retry count has **no bound**: `run_sse_loop` is an unconditional loop and a
resync `Retry` returns to it through `continue`
(`crates/dashboard/src/opencode/mod.rs:438-462`). There **is** exponential
backoff: it starts at 500 ms and doubles to a 30-second cap
(`crates/dashboard/src/opencode/mod.rs:430`, `456-460`). There is also a
**30-second per-request timeout**, contrary to any reading that the individual
HTTP request itself may hang forever: ordinary requests use
`DEFAULT_REQUEST_TIMEOUT` (`crates/opencode-client/src/opencode.rs:245-251`,
`408-415`, `512-519`). A timeout becomes a fatal request error
(`crates/opencode-client/src/opencode.rs:464-475`); an HTTP 5xx becomes an error
with its response body (`crates/opencode-client/src/opencode.rs:490-505`); and a
successful-status error payload without `data` becomes an error
(`crates/opencode-client/src/opencode.rs:556-561`). Connect errors and 401s get
one transport-level re-pair/retry, but other failures do not
(`crates/opencode-client/src/opencode.rs:470-479`, `508-552`). The outer reconnect
loop nevertheless retries the complete resync indefinitely.

The T11 report's central claim is accurate:

> reconnect resync retries as a whole and withholds SSE for every session
>
> — `tasks/2026-09-19-invariant-rebuild-completion/gates/T11-report.md:13-14`

Its accompanying claim needs qualification:

> the still-active periodic sweep preserves state truth at T11
>
> — `tasks/2026-09-19-invariant-rebuild-completion/gates/T11-report.md:14`

The code preserves the last committed snapshots during the failed reconnect
attempt, but the sweep does not guarantee truth for the selectively failing
session. On a probe error the sweep creates `MessageFetch::Failed`, then omits a
full fetch (`crates/dashboard/src/opencode/mod.rs:288-300`); omission later
becomes `NotRequested` (`crates/dashboard/src/opencode/mapper.rs:1821-1830`). On
either `Failed` or `NotRequested`, the mapper preserves text but treats the turn
as running and emits `ObservedTurn::OpenNow`
(`crates/dashboard/src/opencode/mapper.rs:2142-2173`, `2231-2238`). An actually
finished bad session can therefore be shown as running. The report is correct
for healthy sessions' periodic correction, but “preserves state truth” is too
strong for the bad session itself.

## 3. User-visible blast radius

**Reconnect path by itself.** Because no mapper commit occurs until all message
fetches succeed (`crates/dashboard/src/opencode/mod.rs:548-587`), every already
tracked session retains its last committed snapshot. That snapshot is
last-known/possibly stale rather than a newly fabricated reconnect result. This
is distinct from liveness: every session simultaneously loses live attention
signals because the replacement global SSE subscription is never opened
(`crates/dashboard/src/opencode/mod.rs:443-469`), and the server exposes one
global stream for all sessions, as quoted from `SPEC.md:50-52` above.

**With the current 60-second sweep still present.** The sweep is a separate task
from the SSE loop (`crates/dashboard/src/opencode/mod.rs:218-245`) and continues
sleeping for `RECONCILE_INTERVAL` between passes regardless of reconnect state
(`crates/dashboard/src/opencode/mod.rs:353-356`). Healthy sessions can therefore
receive periodic REST corrections, but not low-latency SSE attention signals.
The selectively failing session is worse: as shown in section 2, its failed
message observation can conservatively reopen/render it as running rather than
merely leave a stale truthful snapshot. A successful list call marks the sweep
healthy before any per-session message request is made
(`crates/dashboard/src/opencode/mod.rs:273-289`), so continued selective failures
can still leave the header in reconnecting-with-fresh-sweep health; that derives
as `SseReconnecting` (`crates/dashboard/src/health.rs:176-187`) and renders as
`◐ opencode-degraded` (`crates/dashboard/src/mosaic/mod.rs:343-347`).

**After T13 demotes the state-mutating sweep.** The bad session remains without a
fresh trustworthy state observation, but the larger regression is that every
other session also remains without either reconnect correction or live SSE.
All tracked sessions are in the liveness blast radius; only the one whose
message endpoint fails is in the data-fetch failure domain. This is exactly why
the current behavior cannot be carried across T13 on an undocumented recovery
assumption.

## 4. Verdict and smallest correct next step

**undetermined by documentation**

**Smallest next step: add and execute a pre-T13 “selective reconnect-resync
failure isolation” fix task; T13 remains blocked until it lands.** Keep a failed
session's existing snapshot unchanged (and do not admit a new session whose
current turn cannot be established), continue processing and committing the
other listed sessions, and then reopen the global SSE subscription. A global
`list_sessions()` failure may continue to retry the whole resync. Update R4 and
the reconnect function documentation to describe this partial, conservative
failure behavior; the current text says the adapter runs “one full resync” and
“only then re-subscribes” (`docs/specs/dashboard/client.md` R4, lines 429-436),
while the function documentation says:

> A failed list or message request leaves existing state untouched and
> returns `Retry`; the SSE loop backs off and retries the complete resync
> without opening a new subscription.
>
> — `crates/dashboard/src/opencode/mod.rs:527-531`

The falsification test should drive the real `run_sse_loop` through a reconnect
with two listed sessions: one per-session message request returns 5xx
persistently and the other succeeds. It must prove (1) the healthy session's
resync observation publishes, (2) the failing session publishes no replacement
observation and retains its prior snapshot, and (3) a second `/api/event`
subscription opens without waiting for the failed endpoint to recover. The
existing control-flow test asserts the opposite policy for an undifferentiated
REST failure (`crates/dashboard/src/opencode/mod_tests.rs:854-890`), so the new
test must distinguish global list failure (still retry whole) from selective
message failure (skip only that session).

## 5. Applicability of option (a)

Option (a), **outside contract**, does not apply: no quoted documentation
excludes persistent selective failure. Therefore there is no truthful
outside-contract assumption and rollback trigger to record in `deferred.md`.
If the fix is declined, proceeding to T13 would instead require an explicit
maintainer acceptance of an undocumented lost-attention risk; it must not be
recorded as if the server contract guaranteed recovery.

For clarity, the previously recorded assumption was:

> opencode2's documented session message endpoint recovers; persistent selective
> failure has not been observed.
>
> — `tasks/2026-09-19-invariant-rebuild-completion/deferred.md:17-19`

No governing documentation found in section 1 supports its first clause.
