# T13 escalation brief — pass-1 P1 lies outside the contract's boundary (+ health-semantics question)

**Status:** open, 2026-09-19. Raised from T13's refine-loop pass 1. The
implementer is still in its loop; coding on the affected area is held.

## Calibration

Delivery profile v1 (including its approved unavailable-observation amendment) ·
contract T13 v1 (Review Frame advisor v1). Passes: 1 (independent reviewer
`reviewer-t13`). Artifact reviewed: the working-tree change against HEAD fdd5b9d.

## The reviewer's verdict on the instrument itself: sound

Read-only by construction, with a pre/post `DetailSnapshot` guard that includes
the SSE-advanced `input_watermark`; five distinct classes with `SUPERSEDED`
correctly evaluated first; REST-driven enumeration that includes untracked
routes; a coverage summary distinguishing successful comparisons from
incomparable samples, with unresolved-persistence tracking; stderr-only logging;
and race tests that genuinely fail if the guard is removed. Nothing in this brief
challenges the instrument.

## Finding 1 (P1, reviewer confidence 0.8) — cold-start admission was deleted with the sweep

Removing `run_reconcile_sweep` also removed the adapter's **only cold-start
enumeration-and-admission path**. The deleted sweep's immediate first pass was
the documented cold-start population mechanism (its own replaced comment read
"cold-start population is `run_reconcile_sweep`'s own immediate first pass, not
this loop's job"). Its replacement, `run_divergence_checker`, is read-only by
contract and never admits — behavior 1 forbids it — while `run_sse_loop` sets
`reconnecting = false` before the first connection, so the first connect performs
no resync.

Trigger: start `agentgrid` while a session is already waiting on the user (its
`permission.asked` fired before the TUI connected) or is otherwise emitting no
SSE after start. Impact: that session is never admitted and never appears until
it emits another event — breaking supported workflows 1, 2 and 4 and the
non-deferrable "No lost attention signal" bar. `client.md` R4 still says sessions
are listed "through the same unfiltered call cold start uses", which now nothing
performs. The existing cold-start tests drive the mapper's sweep API directly
(`admit_route` + `begin_sweep`), so the suite stays green and cannot catch it.

**Why this is an escalation rather than an implementer fix:** the reviewer's fix
is a change in `run_sse_loop`, which T13's contract explicitly forbids ("must not
touch the reactive path"). The gap is created by this task's demotion, so
deferring it to T14 leaves the run branch carrying a real cold-start regression in
the meantime.

**Conductor's hypothesis** (for the advisor to test, not endorse): the reactive
design always intended cold start to be "the first time" — Ajeesh's own words are
"sse disconnected? sync+resubscribe - treat it exactly like the first time". T11
built its resync for reconnects only because the sweep's first pass still covered
cold start; the demotion removed that crutch. On that reading the right cut is a
minimal extension of T13's owns to the initial-connection path: cold start
performs the same enumeration-and-admission resync the reconnect path performs,
reusing T11's mechanism rather than adding new machinery.

## Finding 2 (P3, reviewer confidence 0.6) — health loses its reconnecting / sweep-only states

With the sweep demoted and the checker forbidden to write health,
`OpencodeReporter::note_sweep_ok` has no production caller; `derive_opencode`
computes `sweep_fresh` from `last_sweep_ok`, so `sweep_fresh` is permanently
false and `OpencodeState::SseReconnecting` and `SweepOnly` become unreachable. A
lost SSE stream now derives `Unavailable` instead of the previous
reconnecting/degraded state — a user-visible change to health on the single
operator's TUI, plausibly honest but unconfirmed. The existing
`successful_sweep_while_reconnecting_derives_reconnecting` test calls
`note_sweep_ok` directly, so it will not detect the production change.

Question for the advisor: accept `Unavailable` as the honest derivation (and flag
the now-dead states and tests for T14 / Milestone 6 cleanup), or keep
`SseReconnecting` driven by the reconnect flag alone — no sweep-freshness
requirement — and drop `SweepOnly`?

## Requests

1. Rule on the boundary: extend T13 to v2 with the initial-connection path, cut a
   separate task, or defer to T14 — and confirm or correct the cold-start
   mechanism (cold start performing the same resync as a reconnect).
2. Rule on health semantics per finding 2.
3. Re-issue T13's Review Frame if the boundary change is material; otherwise say
   the existing frame stands.
