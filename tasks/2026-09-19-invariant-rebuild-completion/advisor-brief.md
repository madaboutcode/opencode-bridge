<!-- Written at scoping → this run's advisor-brief.md. -->

You are the advisor for the run `invariant-rebuild-completion`
(`tasks/2026-09-19-invariant-rebuild-completion/`). Read the `advisor` skill —
your stance and boundaries. This brief adds what this conductor run asks of
you.

You are already the advisor for this session's prior investigation (same
agent, not respawned) — you have organic context on: the original
"20 sessions show identical running-Nm" symptom, the `FirstObservedOpen`/
`ObservedTurn::OpenNow` root cause, the presentation-fix verdict you gave
(withhold duration, don't qualify it), the discovery that `docs/specs/
dashboard/client.md` R4 already governs this and was never checked first
(your own process-miss note), and the discovery of this larger abandoned
redesign. This brief formalizes that context into the conductor run's
durable record so a resumed session can respawn you from it.

**Draft the delivery profile** from the facts below — `delivery-profile.md`
using its template, in this run dir.

## Source facts

**What this is.** `agentgrid` — a local, single-developer TUI dashboard
(`crates/dashboard`) watching coding-agent sessions (opencode, Claude Code)
across projects. Not a hosted service; no external users; Ajeesh (the
maintainer) is both operator and sole consumer.

**The design being completed.** `tmp/state-tracking-invariants-design.md`
(refined into `tasks/2026-09-14-invariant-rebuild/design.md`), four
invariants:
1. **Containment** (`open_tools ⊆ current_turn`, type-enforced) — **already
   landed**, outside any conductor run: `76791fd`, `45612b5`, `06d1c65`
   (current HEAD; also did a partial spec sync of `client.md` R4 and
   `visuals.md` R6.9 for this invariant only).
2. **Monotonic Epoch** (reordering safety) — not started.
3. **Authoritative Resync** (a REST terminal observation closes all tool
   activity, not just the turn — rule inversion from the old `client.md` R4
   text) — status unclear; needs checking whether Invariant 1's landed work
   already subsumed this (the `ClosedNow` tool-clearing behavior overlaps
   both).
4. **Reactive Transport Liveness** (zero periodic sweeps, zero synthetic
   heartbeats; OpenCode: one handshake to `GET /api/session/active` on
   connect/reconnect only, driven by SSE keepalive/disconnect detection, no
   60s timer; Claude: PID-liveness via `kill(pid, 0)` instead of a 45-minute
   lease) — not started. The currently-running `RECONCILE_INTERVAL = 60s`
   unconditional sweep (`crates/dashboard/src/opencode/mod.rs`) and both
   harnesses' synthetic heartbeat loops are exactly what this invariant
   deletes.

**Why this run exists / prior process failure.** A session on 2026-09-14
started implementing this design, got as far as Invariant 1, then a
follow-on investigation session (toward Invariants 2-4) was interrupted
mid-way with three assumptions never checked and no decision recorded
(`tasks/2026-09-14-invariant-rebuild.handoff.md`,
`tasks/2026-09-14-liveness-lease-invariant-rebuild.handoff.md`). Separately,
an unrelated older approach (T03, "opencode-silence-resync",
`tasks/2026-09-10-liveness-lease/`) was built, found inert in code review
(its trigger's output was never wired to a real consumer), and never
landed — it is superseded by this design, not a dependency. The stale
`tmp/conductor/2026-09-10-liveness-lease.run-state.md` still claims that run
is active; it needs reconciling but is not part of this run's own work.

**Already verified today, ad hoc, before this run existed.**
`GET /api/session/active` — the endpoint Invariant 4 Part B's OpenCode
handshake depends on — confirmed live against the real opencode2 server:
`curl` returns `200 {"data":{}}` when idle, matching the design's claimed
shape. This was the one previously-blocking unverified assumption; it's
resolved.

**Still unverified, carried into this run's scoping.**
- Epoch feasibility on Claude's side: no wire epoch/sequence field exists in
  the Claude hook contract's field table (`docs/specs/dashboard/CLAUDE.md`
  R14) — the design's epoch is adapter-local (incremented on each local turn
  start, stamped onto ingested events, never read off the wire), which
  looks feasible on inspection but hasn't been confirmed against the
  design's exact rule.
- Claude hook `$PPID` reliability: does it identify the Claude process
  itself, or a shell/tmux intermediary that outlives it? Needs a live test,
  not inspection. If unreliable, Invariant 3's Claude-side liveness check
  needs a fallback (the design's own handoff flagged this).

**Folded-in scope, already decided by Ajeesh (2026-09-19, this session).**
The `FirstObservedOpen` display fix (withhold the duration entirely rather
than rendering a false or qualified number) is folded into this run rather
than shipped standalone, because Invariant 4 changes how/when
`FirstObservedOpen` sessions arise at all (handshake-only population, not
every-60s-sweep). Decide its final shape as part of whichever
Invariant 3/4 task touches that display path. Do not ship a qualified
`≥Nm` variant without checking back with you first — your read was that it
doesn't remove the reported harm (cross-session clustering), only the
letter-of-spec violation.

**A live, unresolved disagreement, explicitly not yours to rule on but
relevant input.** Ajeesh's own recollection is that he specified the
reconcile mechanism as reconnect-triggered only (this design's Invariant 4),
not periodic — matching this design exactly. The currently-documented spec
(`client.md` R4, R1.7) still describes periodic/unconditional, because none
of Invariant 4 has landed. This run resolves that disagreement by
implementing Invariant 4 and syncing the spec to match, not by adjudicating
which document was "right" beforehand.

**Release context.** No release in the hosted-service sense — this ships by
being merged to `main` and the maintainer rebuilding/reinstalling the local
binary himself, at his own discretion, on his own machine. Scale: one user,
observed against his own real opencode2 server and Claude sessions (no
production/multi-tenant concerns). Purpose: correctness and honesty of a
locally-run monitoring display — remove the timer-cascade failure mode
described in the source design's Problem Statement, and remove the
misleading-display defect this session's earlier investigation confirmed.

**Constraint carried forward from your last verdict:** the first gate
question for every task in this run is spec conformance — which requirement
already governs this state, and what does it already say — checked before
design, not after.

## Definition-of-ready loop

Work the eight items with me in a question-and-answer loop per the
`conductor` skill's Scoping stage. I'll supply anything you ask for that
isn't already above (ground-truth file locations, milestone boundaries,
role bindings, git policy). Withhold sign-off and name what's soft rather
than approving on my say-so.
