# T08 evidence — does `list_sessions()` include already-finished sessions, and what marks "finished"?

**Verdict: Partial.** `GET /session` (`list_sessions()`) does keep a
finished session in its response — it is never dropped the way
`/api/session/active` drops it (T06). But on the server actually running
right now, **no field in that response distinguishes "finished" from
"running" or "never run."** `outcome` and `time.idle` — the fields
SPEC.md documents and the codebase's own `is_running()` logic
(`crates/opencode-bridge/src/tools.rs:530`, `crates/dashboard/src/opencode/
mod.rs:790`) depend on — were never populated, on this server, even
minutes after a turn provably finished. So a full REST resync via
`list_sessions()` alone closes T06's *admission* gap (the session is
there) but cannot by itself tell "already finished" apart from "still
running" for a session whose whole turn completed during a disconnect
window — it would show up looking identical to a running session.

## Method

Live probe against the running opencode2 service (`http://127.0.0.1:49374`,
paired via `~/.opencode/bin/opencode2 pair`, basic auth), the same
paired instance T06 used. Three throwaway `uv run` Python scripts under
`tmp/` (deleted after use, never committed — no `crates/` edits):

1. Baseline `GET /session?limit=500`, then create a session, prompt it,
   poll `GET /session/{id}` until settled, then re-check `GET /session`
   immediately and 2s later. First attempt used the server's default
   model and hit the same flaky free-model retry loop T06 documented
   (`finish: "error"`, `status 500`); repeated with the same working
   model T06 used (`deepinfra/deepseek-ai/DeepSeek-V4.1-Flash`).
2. Re-fetched the same finished session ~2 minutes later to rule out a
   short propagation delay.
3. Tapped the raw `GET /event` SSE stream while a fresh session ran, to
   confirm independently (outside the REST shape being tested) that the
   turn really did go terminal on the server, then immediately re-fetched
   that same session via `GET /session/{id}` and `GET /session`.
4. Surveyed all 500 real sessions returned by `GET /session?limit=500`
   (server default cap `limit=500`, and the response was exactly 500 —
   this project's server has 500+ historical sessions) for how many carry
   `outcome` or `time.idle` at all.

Server version observed live (from a `session.created` SSE event's own
payload): `0.0.0-beta-17823` — matching `opencode2 --version` for
`~/.opencode/bin/opencode2`. This is *older* than `0.0.0-beta-19234`,
cited in several existing code comments (`crates/opencode-client/src/
opencode.rs:38`, `crates/dashboard/src/opencode/mapper.rs:2141`,
`mapper_tests.rs:1207`) as the version those `outcome`-populated
observations were made against. Flagged, not resolved here: the fields
this task depends on may be version-sensitive, and the shared dev service
this test ran against is currently on an older build than some of the
codebase's own prior verification.

## Observations

**1. A finished session does still appear in `list_sessions()`.**
Every session created in this probe (3 total) remained present in
`GET /session?limit=500` immediately after its turn finished and 2s
later — never removed, unlike `/api/session/active` (T06).

**2. `outcome` and `time.idle` never appeared, on any session checked.**

- Probe session 2 (`ses_f45cd0b87ffeHesb3GaI3U1LhE`): prompted with
  `deepinfra/deepseek-ai/DeepSeek-V4.1-Flash`. `GET /session/{id}/message`
  showed the assistant message completed normally
  (`"finish": "stop"`, `"rawFinish": "stop"`, real `cost`/`tokens`,
  `time.completed` set) within ~2s of the prompt. But `GET /session/{id}`
  at that same moment, again ~2 minutes later, and inside `GET /session`'s
  list both showed:
  ```json
  {"id": "ses_f45cd0b87ffeHesb3GaI3U1LhE", "cost": 0.0021683360000000003,
   "tokens": {"input": 10825, "output": 3, ...},
   "time": {"created": 1789830296698, "updated": 1789830296710}, ...}
  ```
  No `outcome` key at all (not `null` inside an object — the field is
  simply absent from the JSON), and no `time.idle` key either.

- Probe session 3 (`ses_f45ca59a6ffe77v32LMjUL8GXZ`), captured on the raw
  SSE tap: the full event sequence for the turn was observed directly —
  `session.created` → `session.step.started` → `session.text.started` →
  `session.text.delta` (`"pong"`) → `session.text.ended` →
  `session.step.ended` (`"finish": "stop"`) → `session.usage.updated` →
  **`session.execution.succeeded`** (the exact terminal event
  `crates/opencode-bridge/src/sse.rs`'s `handle_event` and SPEC.md §1
  expect). Immediately after observing `session.execution.succeeded` on
  the wire, `GET /session/{id}` and `GET /session` were re-fetched for
  this same session id: both still had no `outcome` and no `time.idle`,
  only the updated `cost`/`tokens`. The terminal event fires on the SSE
  stream; it does not get written back into the REST session resource on
  this server.

- Survey of all 500 sessions in `GET /session?limit=500` (real historical
  sessions, oldest observed `time.created` timestamps predating this
  probe by a wide margin): **0 of 500** had `outcome` set, and **0 of
  500** had `time.idle` set. This includes sessions whose `time.updated`
  is long past `time.created`, which by every other signal (age, prior
  evidence in `docs/internal/opencode-sse-event-catalog-2026-09-01.md`
  documenting these as ordinary finished sessions) are not still running.

**3. No delay to measure.** Since the field never appears through this
call path (not at t=0, not at t=+2s, not at t=+2min), there is no
propagation delay to characterize — this isn't a "the list is briefly
stale" situation, it's "this field is not written to the REST session
resource on this server," full stop, as directly observed.

**4. `cost`/`tokens` are not a substitute finished-vs-running signal.**
They update to reflect a completed turn's actual usage (confirmed above),
but T06's evidence already showed `/api/session/active` accrues the same
kind of usage numbers *while a turn is still running* — a nonzero
`cost`/`tokens` value on `list_sessions()` means "a turn happened here,"
not "the turn is done."

## Cross-check against the codebase's own running-detection logic

`crates/opencode-bridge/src/tools.rs:530` / `crates/dashboard/src/opencode/
mod.rs:790` (`is_running`):

```rust
info.outcome.is_none()
    || info.time.idle.map(|idle| idle < info.time.updated).unwrap_or(true)
```

Given what this probe observed — `outcome` absent and `time.idle` absent
on every session checked, finished or not — this expression evaluates to
`true` (via the `unwrap_or(true)` branch) for every session in
`list_sessions()` on this server, regardless of actual completion state.
Applied naively to a full `list_sessions()` resync, this logic would
currently show every admitted session, including ones that finished
minutes or weeks ago, as "running." This is a live property of the
dependency this logic reads, observed as a byproduct of answering T08's
question — not a claim that `reconcile()` or the dashboard's production
behavior is broken (that would need its own targeted check against
running code, not just the REST call it depends on), but a fact that
bears directly on it and is flagged here rather than chased further,
per this task's boundaries.

## Conclusion for Milestone 4a scoping

`list_sessions()` (`GET /session`) is confirmed live to include finished
sessions — it correctly closes T06's *admission* gap (a session that
starts and finishes entirely within a disconnect window will be present
in the next full resync, unlike `/api/session/active`). But it does not,
by itself, let a resync "treat it exactly like the first time" and also
know the session is already done: the wire fields this codebase already
relies on for that (`outcome`, `time.idle`) were not observed to populate
at all on the currently-running server, for a session independently
confirmed finished via its own message data and a captured
`session.execution.succeeded` SSE event. A resync built on `list_sessions()`
still needs a way to establish terminal state per admitted session
(a message/`final_turn` check, or an SSE-driven reconcile going forward)
— it cannot assume `outcome` will be there to read, at least not against
this server version. Whether that's a version-specific regression (server
is on `beta-17823`, older than the `beta-19234` some existing comments
cite) or the documented behavior no longer holds should be resolved before
M4a locks in `outcome`-field reads as its correctness mechanism.
