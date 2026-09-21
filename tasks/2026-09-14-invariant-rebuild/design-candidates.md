# Invariant rebuild — candidates

Links: [problem model](design-model.md), [scenarios](design-scenarios.md).

26 scenarios, all supported. 13 facts, 12 verified, 1 assumed (F6: response
shape of `/api/session/active`; does not gate the model choice — fallback to
filtered `list_sessions` is proven).

## Gaps in the design doc's proposed model

Before presenting candidates, three problems in
`tmp/state-tracking-invariants-design.md`'s model surfaced during scenario
analysis against the code:

### Gap 1: NeedsAttention is not a phase — it's orthogonal

The design doc proposes `SessionState` as a three-variant enum:
`Idle / Running / NeedsAttention`. But the current code (F12) shows a session
can be simultaneously Running (tools executing) and needing human attention
(one tool waiting for input). `attention()` at `machine.rs:1155` checks
`active_human_wait` first, independently of the turn/tool phase.

Making `NeedsAttention` a variant forces a choice: either tools are dropped
when a human wait begins (wrong — other tools keep running), or tools are
duplicated into the NeedsAttention variant (complex, error-prone).

**The fix**: the phase enum should have only two variants — `Idle` and
`Running`. Human attention stays as an orthogonal slot
(`active_human_wait: Option<HumanWait>`) on the shared struct, computed into
the display's `AttentionState` at projection time. This matches the current
code's architecture, just with a type-enforced phase instead of the flat
`turn + open_tools` pair.

### Gap 2: Epoch is defense-in-depth, not load-bearing

The design doc presents the monotonic epoch (Invariant 2) as equal in weight
to containment (Invariant 1). Scenario analysis against containment shows:

- **S6 (orphan tool)**: Containment handles it — TurnEnded drops `open_tools` by construction.
- **S12 (TurnEnded before ToolFinished)**: Same — containment drops the orphan.
- **S13 (stale TurnStarted)**: Epoch would reject it. Without epoch, the session briefly shows as Running until the next event or REST observation corrects it. Self-correcting.
- **S14 (stale ToolStarted in new turn)**: Epoch would reject it. Without epoch, a spurious tool appears until the turn ends. Self-correcting.

Once containment holds, no stale event can create a **permanent** incorrect
state — every orphan is cleared at the next turn boundary. Epoch prevents
**transient** cosmetic errors (S13, S14) for scenarios that require event
reordering across turn boundaries.

Additionally, no wire-level epoch exists (F1, F3). A dashboard-generated
epoch incremented on TurnStarted has no way to tag incoming events — it can
only compare "did this event arrive while we were in the same turn it expects?"
which is less reliable than a source-stamped epoch.

**Assessment**: Epoch is a worthwhile optimization for Claude (where hook
reordering is more common), but the system is safe without it. Do not design
the model around it; add it as an ingress filter if desired after
containment is proven.

> **Superseded note (added 2026-09-19)**: this section (and the "already
> available via the 60s sweep" / "current SSE + periodic REST sweep already
> provides the same eventual reconciliation" reasoning further below) reflects
> this document's 2026-09-14 scope, not the final decision. Invariant 4
> (`tmp/state-tracking-invariants-design.md`) decides against any periodic
> REST poll for OpenCode — reactive SSE-driven resync (handshake on
> reconnect) replaces it entirely. See
> `tasks/2026-09-19-invariant-rebuild-completion/PLAN.md` Milestone 4a.

### Gap 3: Claude still needs periodic probing

The design doc's Invariant 4 ("Reactive Transport Liveness — zero sweeps, zero
heartbeats") does not apply to Claude. Claude has no persistent transport to
react to (no SSE, no TCP connection). "Reactive" works for OpenCode because
SSE keepalive timeout triggers reconnect. For Claude, the only crash-detection
mechanism is an active PID check, which requires periodic execution.

For OpenCode, the 60s reconcile sweep can be replaced by a reconnect
handshake — genuinely reactive. For Claude, a periodic PID liveness check
(e.g., every 30s for sessions in Running phase) is needed. This is simpler
and faster than the current 30s heartbeat loop (one `kill(pid,0)` syscall
vs. constructing and publishing a full synthetic snapshot), but it is still
periodic.

**Assessment**: "Zero sweeps, zero heartbeats" is accurate for OpenCode but
not for Claude. The Claude adapter needs a lightweight liveness monitor. Call
it what it is.

---

## Candidate A: Type-enforced containment

**Model**: `SessionState` splits into a shared core struct (descriptor,
human-wait, content, timestamps) and a two-variant phase enum
(`Idle` / `Running`). `open_tools` exists only inside `Running`. Turn-end
transitions to `Idle`, dropping tools by construction. Human attention is
orthogonal — a slot on the core struct, not a phase variant.

**Mechanism**: Algebraic data type (Rust enum). The compiler enforces that
`open_tools` cannot be accessed outside `Running`. Pattern: type-state
machine.

**Recovery**: OpenCode — reconnect handshake via `/api/session/active` (or
filtered `list_sessions` as fallback) transitions stale Running→Idle. Claude
— periodic PID liveness check (every 30s, `kill(pid,0)`) with a short
backstop timeout (2–5 min) for PID-recycling edge case.

**Epoch**: Optional ingress filter. Not load-bearing.

**Special cases**: 1. `ToolStarted` arriving in `Idle` phase (S9, S15) must
implicitly transition to `Running` — a tool's arrival is evidence of
execution even without a preceding `TurnStarted`. This is a defined
transition, not an exception to the model.

**Worst scenario**: S19 (dashboard restart loses Claude sessions). Inherent
to push-only; no design fixes it.

**Gives up**: The flat struct's flexibility — adding a field that should
exist in all phases requires adding it to the core struct, not just the
`SessionState`. Every caller that accesses phase-specific state must
pattern-match.

## Candidate B: Clearing discipline (flat struct + explicit invalidation)

**Model**: Keep the current flat struct. Add `open_tools.clear()` on
TurnEnded, ClosedNow, and TurnStarted (the three invalidation points the
tree identified at {id:171}, {id:174}). Uses the same correlations as
Candidate A, just enforced by convention rather than the type system.

**Mechanism**: Runtime discipline. Every code path that transitions the
turn must also clear tools. Pattern: convention-enforced invariant.

**Special cases**: 0 visible, 1 hidden — any new code path that transitions
the turn without clearing tools reintroduces the original bug.

**Worst scenario**: A contributor adds a turn-closing path and forgets the
clearing call. The original bug returns. This is the exact failure mode that
produced the current problem (spec R4 line 464 forbade clearing, and the
code obeyed).

**Gives up**: Compile-time safety.

## Candidate C: Event log with fold

**Model**: Don't maintain mutable `SessionState`. Store the last N
`CanonicalEvent`s per session. Compute the projection by folding the event
log on demand (or incrementally with a cached intermediate).

**Mechanism**: Replay from clean state. No orphan is possible because the
fold starts from empty and processes events in order.

**Against the tree**: Fails on the core failure category. The orphan-tool
bug is a *missed event* problem ({id:34}–{id:57}). The event was lost at the
wire level — it never reached the dashboard. A fold over the same incomplete
log produces the same orphan. An event log helps only if the log is complete,
which requires the ability to re-fetch events from the source — available for
OpenCode (REST message list), unavailable for Claude (no pull channel).

**Special cases**: every scenario in the "event is lost" branch ({id:34})
is unresolved.

**Worst scenario**: S6 (lost ToolFinished) is reproduced identically — the
log never contained the event, so the fold leaves the tool open.

**Gives up**: Recovery from missed events (the entire problem).

**Assessment**: Eliminated. Event-sourcing solves a different problem
(reproducibility, auditing) — not missed events in a lossy push channel.

## Candidate D: REST-primary for OpenCode, reducer for Claude

**Model**: OpenCode sessions use REST as sole state source. SSE is a
"something changed" notification that triggers an immediate REST fetch.
No local state machine for OpenCode — the REST response IS the state.
Claude keeps a reducer (no REST available).

**Mechanism**: Poll-on-notify. SSE frame arrives → `GET /api/session/{id}`
→ projection from the response.

**Against the tree**: Handles all event-loss scenarios for OpenCode (REST
is authoritative; {id:35}–{id:57} resolved by fetch). Doesn't improve Claude
at all. Adds a REST round-trip to every state change (~5ms over loopback).

**Special cases**: 1 — REST fetch fails (server overloaded, restart in
progress). Must fall back to SSE-only state, which has the orphan problem.

**Worst scenario**: REST latency visible during rapid tool churn (multiple
tools starting/finishing per second) — each state change waits for HTTP
round-trip before the display updates. Current SSE-only path: instant.

**Gives up**: Instantaneous SSE-driven display updates for OpenCode. The
dashboard shows real-time status of fast-moving agent sessions; adding 5ms
per event is observable during rapid tool execution.

**Assessment**: Viable but dominated. The latency cost buys no safety
benefit that Candidate A doesn't already provide (containment invalidates
stale evidence at turn boundaries; REST reconciliation is the fallback for
longer-duration divergence, already available via the 60s sweep). The only
advantage over A is that REST-primary never has stale local state for
OpenCode, but A's local state is only transiently wrong (until the next turn
boundary), and the current SSE + periodic REST sweep already provides the
same eventual reconciliation without sacrificing latency.

---

## Recommendation: Candidate A (type-enforced containment)

**Why A over B**: the tree's challenge phase ({id:162}–{id:165}) shows the
problem is stale evidence persisting without invalidation. Both A and B add
the same invalidation points (TurnStarted, TurnEnded, ClosedNow clear
tools). The difference is enforcement: A makes the stale state
unrepresentable, B makes it clearable. This system's actual failure history
is a spec rule that *forbade* the clearing — runtime discipline failed not
because developers forgot, but because a deliberate spec decision prevented
it. Type enforcement is immune to spec decisions about clearing because
there is nothing to clear — the state doesn't exist.

**Why A over C**: C doesn't solve the problem (missed events produce the
same orphan in a fold as in a reducer).

**Why A over D**: D adds latency with no safety benefit A doesn't already
provide. REST reconciliation is valuable as a fallback (already exists),
not as the primary path.

**Assumption that would change**: if the Phase enum created so many
pattern-match sites that maintenance cost exceeded the safety benefit.
The current code has ~10 methods accessing `turn` or `open_tools`;
converting them is bounded.

**Adjustments from the design doc**: (1) two-variant enum, not three —
NeedsAttention is orthogonal (Gap 1). (2) Epoch optional, not core (Gap 2).
(3) Claude PID probing out of scope for this work.

## Open preference questions

None.

## Decision

Candidate A chosen. Gap 3 (Claude periodic PID probing) out of scope for this
work — existing lease/backstop mechanisms remain for Claude crash detection.
2026-09-14.
