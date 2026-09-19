# Invariant rebuild — design

Links: [model](design-model.md), [scenarios](design-scenarios.md),
[candidates](design-candidates.md) (chosen: Candidate A, type-enforced
containment).

> **Scope note (added 2026-09-19)**: this design covers Invariant 1
> (Containment) only. Below, "Claude PID probing is out of scope" and "the
> heartbeat loop and scheduling — unchanged" describe what stayed untouched
> *for this document's scope* — they are not the decided end state. The
> decided approach for adapter liveness (delete the periodic REST sweep and
> the synthetic heartbeat; use reactive SSE-driven resync instead) is
> Invariant 4, specified in `tmp/state-tracking-invariants-design.md` and
> scheduled as Milestone 4a/4b in
> `tasks/2026-09-19-invariant-rebuild-completion/PLAN.md`.

> **Erratum (2026-09-19)**: wherever this document refers to the lease backstop
> (`MAX_LIFETIME_MILLIS`), the current implementation value is **ten minutes**
> (`crates/dashboard/src/session_state/machine.rs:312`), not the 45 minutes
> quoted in `tmp/state-tracking-invariants-design.md` — verified by T15
> (`tasks/2026-09-19-invariant-rebuild-completion/evidence/T15-claude-liveness-inventory.md` §1).
> Milestone 4b's deletion target is that ten-minute lease plus the 30-second
> synthetic heartbeat. Nothing else in this document's scope note changes.

## Summary

Replace `SessionState`'s flat `turn: Turn` + `open_tools: HashMap` with a
two-variant `Phase` enum (`Idle`/`Running`). `open_tools` exists only inside
`Running` and is dropped by construction on any Idle transition. Human
attention remains an orthogonal slot, not a phase variant.

Claude PID probing is out of scope. The existing lease backstop
(`MAX_LIFETIME_MILLIS`) remains for Claude crash detection. OpenCode recovery
is via reconnect + REST handshake (existing mechanism; `/api/session/active`
endpoint addition deferred until response shape is verified live).

## Key decisions

1. Two-variant phase enum, not three — NeedsAttention is orthogonal (design-candidates.md, Gap 1).
2. Epoch is optional defense-in-depth — not implemented in this work (design-candidates.md, Gap 2).
3. Lease/heartbeat machinery remains for Claude — simplified but not deleted (Gap 3 out of scope).
4. `ToolStarted` in `Idle` phase implicitly transitions to `Running` — a tool's arrival is evidence of execution (scenario S9, S15).
5. `TurnStarted` in `Running` phase replaces the current Running — drops old tools, starts fresh (scenario S7 recovery path).

## Items needing review

- D5 (TurnStarted replaces Running): the current code's `on_turn_started`
  does NOT clear `open_tools` — it only GCs expired ones. The new design
  drops all tools on TurnStarted (the old turn's tools are done). This is a
  behavior change. Is there a case where tools from a previous turn should
  survive into a new one? I believe not — a new turn means the assistant
  received new user input, which requires the previous turn to have completed.
  But this should be verified against both harnesses' event sequences.

---

## Data model

```rust
/// Phase-independent state shared across Idle and Running.
struct SessionCore {
    descriptor: Descriptor,
    active_human_wait: Option<HumanWait>,
    terminal_attention: Option<(NeedsKind, Timestamp)>,
    current_action: Option<String>,
    recent_actions: VecDeque<String>,
    files_touched: Vec<String>,
    last_user_prompt: Option<String>,
    final_assistant_text: Option<String>,
    activity_revision: u64,
    last_semantic_change_at: Timestamp,
    freshness_at: Timestamp,
    last_emitted_update_at: Timestamp,
    next_heartbeat_due: Option<Instant>,
    created_at: Timestamp,
    idle_via_event: bool,
}

/// The two phases a session can be in. open_tools exists only inside
/// Running — the compiler enforces that tools cannot outlive a turn.
enum Phase {
    Idle,
    Running {
        turn_basis: TurnBasis,
        open_tools: HashMap<ToolId, OpenTool>,
        /// Renewed by any event reaching apply(). The lease basis for
        /// MAX_LIFETIME_MILLIS — kept here because it is only meaningful
        /// while Running (Idle sessions have no lease to check).
        last_activity_at: Timestamp,
    },
}

struct SessionState {
    core: SessionCore,
    phase: Phase,
}
```

### What moves where

| Current field | Destination | Reason |
|---|---|---|
| `turn: Turn` | Replaced by `Phase` enum | Turn-open is now `Phase::Running`; turn-closed is `Phase::Idle` |
| `open_tools` | `Phase::Running` | Containment invariant — cannot exist outside Running |
| `last_activity_at` | `Phase::Running` | Lease basis only meaningful while running |
| `idle_via_event` | `SessionCore` | Read by `category()` in both phases |
| All other fields | `SessionCore` | Phase-independent |

### TurnBasis

Unchanged from current:
```rust
enum TurnBasis {
    EventStarted(Timestamp),
    FirstObservedOpen(Timestamp),
}
```

`Phase::Running` always has a `turn_basis`. The current code's
`Turn::NoTurn + non-empty open_tools` (tools without a turn) becomes
`Phase::Running { turn_basis: EventStarted(tool_started_at), ... }` —
the tool's own timestamp serves as the turn basis when no TurnStarted
preceded it.

## Transition table

| From | Event | To | Effect |
|---|---|---|---|
| Idle | TurnStarted | Running | New Running with empty open_tools, EventStarted basis. Clear files_touched, retire uncorrelated wait, reset idle_via_event |
| Idle | ToolStarted | Running | New Running with one tool, EventStarted(tool.at) basis. Tool's arrival implies a turn |
| Idle | SessionObserved(OpenNow) | Running | New Running with empty open_tools, FirstObservedOpen basis |
| Idle | SessionObserved(ClosedNow) | Idle | Update terminal_attention. No-op if already matches |
| Idle | TurnEnded | Idle | Update terminal_attention, text. No-op if turn already closed |
| Idle | ToolFinished | Idle | No-op (unknown tool ID — tool was already dropped or never seen) |
| Idle | SessionEnded | Gone | Registry removes machine |
| Running | TurnStarted | Running | **Replace** current Running — drops all open_tools, starts fresh. New basis, reset idle_via_event |
| Running | ToolStarted | Running | Insert tool into open_tools (existing ID dedup/conflict rules unchanged) |
| Running | ToolFinished | Running or Idle | Remove tool. If no tools remain and close_if_nothing_blocks fires, stay Running (turn still open). Phase doesn't change on ToolFinished alone — turn closure is required for Idle transition |
| Running | ToolProgressed | Running | No-op (activity_revision advances via apply bookkeeping) |
| Running | TurnEnded | Idle | **Drop all open_tools** (containment). Update terminal_attention, text. Set idle_via_event if nothing was blocking |
| Running | SessionObserved(ClosedNow) | Idle | **Drop all open_tools** (containment). Update terminal_attention |
| Running | SessionObserved(OpenNow) | Running | No-op (already running, preserve existing basis) |
| Running | HumanAttentionRequested | Running | Set active_human_wait on core (orthogonal — doesn't change phase) |
| Running | SessionEnded | Gone | Registry removes machine |

### Correction to "ToolFinished → Idle"

ToolFinished alone does NOT transition to Idle. In the current code,
`on_tool_finished` removes one tool from `open_tools` but never touches
`turn`. With the Phase enum, removing the last tool from a Running variant
does not transition to Idle — the turn is still open. Only TurnEnded,
SessionObserved(ClosedNow), or SessionEnded cause an Idle transition.

This means: if all tools finish but TurnEnded hasn't arrived yet, the session
stays in `Running { open_tools: empty, ... }`. This is correct — the
assistant is still in its turn (thinking, about to use another tool, or
composing its response). The turn isn't over until TurnEnded says so.

## Liveness and lease (unchanged scope)

`last_activity_at` moves into `Phase::Running` and is renewed by any event
reaching `apply()` while Running (same rule as current). `MAX_LIFETIME_MILLIS`
bounds the lease.

`heartbeat_eligible(now)` checks: is phase Running AND
`now - last_activity_at <= MAX_LIFETIME_MILLIS` AND (turn basis is
EventStarted OR a tool with `now - started_at <= MAX_LIFETIME_MILLIS`
exists)? REST-only FirstObservedOpen basis does not create heartbeat
eligibility (unchanged from current).

`category(now)` and `LivenessBasis` simplify: `turn_open` is now just
`matches!(phase, Phase::Running { .. })`. `tool_open` / `freshest_open_tool_started_at`
read from the Running variant's `open_tools`. If phase is Idle, both are
false/None by construction.

`displayed_last_updated(now)` unchanged in logic: while a lease blocks,
report `last_activity_at`; otherwise `last_semantic_change_at`.

## Attention projection (unchanged logic, simpler implementation)

```
fn attention(core: &SessionCore, phase: &Phase, now: Timestamp) -> AttentionState {
    // 1. Human wait takes precedence (orthogonal to phase)
    if let Some(wait) = &core.active_human_wait {
        return NeedsYou { kind: wait.kind, turn_ended: wait.since };
    }
    // 2. Running phase with valid lease
    if let Phase::Running { .. } = phase {
        if category(now) == Category::Running {
            return Running { turn_started, liveness };
        }
    }
    // 3. Terminal attention from last turn
    if let Some((kind, turn_ended)) = core.terminal_attention {
        return NeedsYou { kind, turn_ended };
    }
    // 4. Default
    Idle { last_update: core.last_semantic_change_at }
}
```

No change to the three AttentionState variants or their semantics.

## Component decomposition

One decomposition — the existing layer structure is correct. The change is
within `machine.rs`'s data model. No new components, no new boundaries.

### What changes

| Component | Change | Scope |
|---|---|---|
| `session_state/machine.rs` | struct→Phase enum, retarget all methods | Primary — ~600 lines touched |
| `session_state/machine_tests.rs` | Update construction helpers, add containment property tests | Secondary |
| `snapshot.rs` (`LivenessBasis`) | Simplify construction — no longer needs separate turn_open/tool_open booleans; can derive from Phase | Minor |
| `session_state/registry.rs` | Minimal — registry delegates to machine; may need updated cached-projection handling | Minor |
| `session_state/publication.rs` | Minimal — heartbeat_tick logic unchanged, machine interface unchanged | Minor |
| `opencode/mapper.rs` | No change — mapper produces CanonicalEvents, unaware of machine internals | None |
| `claude/` | No change — same reason | None |
| `shell/reclassify.rs` | No change — reads LivenessBasis, which still exposes category() | None |

### What does NOT change

- The `CanonicalEvent` union and its envelope (events.rs) — untouched.
- The mapper layer — both harness mappers produce the same events.
- The registry/publication boundary — `apply()` still returns `Transition`.
- The `SessionProjection` shape — unchanged.
- The `AttentionState` enum — unchanged.
- The heartbeat loop and scheduling — unchanged.
- The Fence/watermark logic in OpenCode's mapper — orthogonal.

### Invariant enforcement

| Invariant | Enforcer | Mechanism |
|---|---|---|
| Containment: open_tools cannot outlive a turn | Rust compiler | open_tools exists only inside Phase::Running; transitioning to Phase::Idle drops it |
| One enforcer | machine.rs is the only component that reads or writes Phase | Registry and publication delegate; shell reads only the projected AttentionState |

## Contracts

### machine.rs changes to existing CONTRACT

GUARANTEES additions:
- `open_tools` cannot exist outside `Phase::Running`. Any transition to
  `Phase::Idle` drops all tools by construction (containment invariant).
- `TurnStarted` in `Running` phase replaces the entire Running variant,
  dropping all tools from the prior turn.
- `ToolStarted` in `Idle` phase creates a new `Running` variant (implicit
  turn — a tool's arrival is evidence of execution).

GUARANTEES removals:
- Remove the lease-related guarantee about `open_tools` never being mutated
  by expiry — open_tools cannot survive past a turn boundary, period.
- GC-at-turn-boundary hygiene is unnecessary — tools are dropped structurally.

KNOWN LIMITATIONS update:
- Remove the `idle_via_event` / `apply_observed_turn` coverage gap note — with
  the Phase enum, `Phase::Idle` is itself the idle evidence. `idle_via_event`
  may simplify or be removed entirely (a session in `Phase::Idle` is idle by
  definition).

### snapshot.rs (LivenessBasis) contract update

`LivenessBasis::new` signature simplifies: instead of four separate booleans
and timestamps, it can take a reference to `Phase` (or the derived facts
from it). The `category()` logic is unchanged in substance.

## Pressure test (against scenario table)

| Scenario | Component | Contained? |
|---|---|---|
| S6 (orphan tool) | machine.rs Phase::Running→Idle drops tools | Yes, by construction |
| S7 (orphan turn) | machine.rs TurnStarted replaces Running | Yes |
| S10 (both lost) | OpenCode: REST ClosedNow→Idle. Claude: lease expires | Yes |
| S12 (TurnEnded before ToolFinished) | Idle transition drops tools | Yes |
| S13 (stale TurnStarted) | Creates transient Running; self-corrects | Accepted (cosmetic, bounded) |
| S14 (stale ToolStarted) | Creates transient tool; dropped at next turn-end | Accepted (cosmetic, bounded) |
| S15 (Claude ToolStarted before TurnStarted) | Idle→Running via D4 | Yes |
| S17 (Claude killed) | Lease expires → heartbeat stops → ages off display | Yes (existing mechanism) |
| S19 (dashboard restart, Claude) | State lost, no recovery | Documented limitation |

Every supported scenario is contained by the design. S13 and S14 are
cosmetic and self-correcting; epoch would eliminate them but is not
implemented in this work.

## Implementation sequence

1. Refactor `SessionState` in `machine.rs`: introduce `SessionCore` + `Phase` enum.
   Retarget all methods. Every `self.state.turn` and `self.state.open_tools`
   access becomes a pattern match on `self.state.phase`.

2. Update `on_turn_ended` and `apply_observed_turn(ClosedNow)`: transition to
   `Phase::Idle` (which drops open_tools by construction). Remove explicit
   `gc_expired_tools` calls — containment handles it.

3. Update `on_turn_started` in Running: replace the Running variant entirely
   (drops old tools).

4. Add `ToolStarted` in Idle path: create `Phase::Running` with one tool.

5. Update `liveness_basis()`, `heartbeat_eligible()`, `blocking_turn()`,
   `blocking_tool_exists()`, `displayed_last_updated()`, `category()`:
   pattern-match on Phase to extract fields.

6. Update `machine_tests.rs`: adjust construction helpers, add containment
   property tests (orphan tool impossible, TurnStarted drops tools).

7. Update `LivenessBasis::new` in `snapshot.rs` if interface changes.

8. Verify: `make build && make test && make clippy && make fmt`.
