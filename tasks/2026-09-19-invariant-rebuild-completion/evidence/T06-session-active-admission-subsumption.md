# T06 evidence — does `GET /api/session/active` subsume new-route admission?

**Verdict: No.** `/api/session/active` only ever lists sessions with a turn
currently in flight. A session that starts and finishes its whole turn
between two reconnect events never appears in this endpoint's response —
confirmed by direct observation below, not inferred. The reconnect
handshake can replace the sweep's *staleness/liveness* role but cannot
replace its *new-route admission* role; that still needs `list_sessions`
(`GET /session`, unfiltered by running state) or an equivalent
enumeration.

## Method

Live probe against the running opencode2 server (`http://127.0.0.1:49374`,
paired via `opencode2 pair`), using a throwaway Python script
(`uv run`, deleted after use — never committed) that called `GET
/api/session/active`, `POST /api/session`, `POST /api/session/{id}/prompt`,
and `GET /api/session/{id}` directly with the paired basic-auth creds. No
`crates/` code was touched.

Three states were exercised on real sessions:

1. **Idle, no sessions at all** — baseline.
2. **Session created but not yet prompted** — tests whether existence alone
   (vs. a turn in flight) is enough to appear.
3. **Session with a turn actually running, then completed** — polled
   `/api/session/active` at ~20-50ms intervals across the whole turn to
   catch the exact moment of appearance and disappearance.

## Observations

- Baseline, idle: `GET /api/session/active` → `200 {"data": {}}`.
- Session created (`POST /api/session`), no prompt sent yet:
  `GET /api/session/active` → `200 {"data": {}}` — a session that exists
  but has never had a turn does not appear.
- Prompt fired (`POST /api/session/{id}/prompt`, model
  `deepinfra/deepseek-ai/DeepSeek-V4.1-Flash`, trivial one-word-reply
  prompt). The `POST` itself returned in ~26ms (fire-and-forget; it does
  not block for the turn). Polling `/api/session/active` from t=0:
  - t=0.001s: `{"data": {}}` (before the runtime picked up the turn)
  - t=0.051s through t=0.871s (35 consecutive polls at ~20-25ms spacing):
    `{"data": {"ses_f45d73180ffelzeNS0fyvZEbmo": {"type": "running"}}}`
  - t=0.909s: `{"data": {}}` — the session id is gone entirely, not marked
    with a different `type`.
  - Confirmed via `GET /api/session/{id}` at this point: the session is
    real and complete (`cost: 0.00217`, `tokens.output: 2`,
    `time.updated` past `time.created`) — it simply isn't present in
    `/session/active` anymore.
  - Re-checked 2s later: still `{"data": {}}`. The session does not
    reappear once finished; there is no "recently finished" state in this
    endpoint.

  (An earlier run against the default free model, `opencode/jev-1.13-free`,
  hit a flaky upstream 500 and got stuck retrying — that session stayed
  `"type": "running"` for the life of the retry loop until manually
  interrupted via `POST /session/{id}/interrupt`, at which point
  `/session/active` immediately went back to `{}`. This is consistent with
  the same finding: the endpoint tracks "turn in flight," full stop,
  regardless of how that turn ends.)

## The concrete gap case

A session whose entire turn (start → finish) falls between two reconnect
polls is a real, reproducible case, not a hypothetical: the observed run
above went from "doesn't exist" to "finished" in 0.9 seconds. Any consumer
polling `/api/session/active` on a coarser cadence than that (the
reconnect handshake, at connection time or on any interval slower than
turn duration) would see `{}` on both sides of the turn and never learn the
session existed, ran, or produced output — the entry is deleted outright
on completion, not demoted to some observable "finished" state.

## Cross-check against the sweep's admission loop

`crates/dashboard/src/opencode/mod.rs:260-264`:

```rust
for info in &sessions {
    if runtime.mapper.key_for_native(&info.id).is_none() {
        admit_route(&mut runtime, &info.id, info, false);
    }
}
```

`sessions` here is the full result of `client.list_sessions()`
(`GET /session?limit=500`, `crates/opencode-client/src/opencode.rs:762`) —
unfiltered by running state, and unconditionally admits *any* native
session id the runtime hasn't tracked yet, running or not. That includes:
sessions that already finished before the dashboard ever saw them,
sessions created by another client (TUI, another bridge) with no turn in
flight at admission time, and the exact same-turn-between-polls case above.
`/api/session/active` structurally cannot serve this population — it has
no entry for a session unless a turn is in flight *at the moment of the
call*.

`crates/opencode-client/src/opencode.rs` has no existing client method for
`/api/session/active` — only `list_sessions()` (`GET /session`),
`get_session()` (`GET /session/{id}`), `list_messages`, and the
permission/model/agent listers. Nothing in the client crate today reads
`/api/session/active` at all; the only prior evidence of its shape was the
ad hoc idle-state `curl` in `PLAN.md`'s "Already checked" section, which
this investigation supersedes with the running/finished states it didn't
cover.

## Conclusion for Milestone 4a scoping

The reconnect handshake against `/api/session/active` can replace the
sweep's *staleness/liveness correction* role (SPEC's `Current`/`SessionGone`
tracking for routes already admitted) — that's a legitimate reactive
signal for "is this known session still running." It cannot replace the
sweep's *new-route admission* role at `mod.rs:260-264`. Deleting the sweep
function outright would silently stop admitting: (a) sessions that
complete faster than the reconnect cadence, and (b) any pre-existing
session with no turn in flight when the handshake fires. Milestone 4a's
"delete the sweep" scope must keep some enumeration path (`list_sessions`
or equivalent) for admission, even if the liveness/staleness half of the
same function is replaced by the reconnect handshake.
