# T04 Evidence — Invariant 1 Spec Sync

**Task:** Update three spec files to accurately describe the landed Phase/ClosedNow behavior (Invariant 1 Containment).

**Grounding:** All corrections verified against `crates/dashboard/src/session_state/machine.rs`:
- Phase enum definition (lines 344-362)
- `SessionObserved(ClosedNow)` → `Phase::Idle` transition (lines 997-1013, `apply_observed_turn`)
- `TurnEnded` → `Phase::Idle` transition (lines 1218-1260, `on_turn_ended`)
- `open_tools` scoping (only inside `Phase::Running`, lines 352-361)

---

## `docs/specs/dashboard/client.md` — R4 (remainder)

**What changed:**
- Lines 464-471 ("A current terminal observation...") expanded to explicitly describe the terminal verdict behavior and its containment.

**Before (lines 464-471):**
```
A current terminal observation closes the turn and drops every open tool by
construction (revised 2026-09-14 — a terminal observation and an open tool
can no longer coexist in a session's tracked state; a prior revision of
this rule preserved open tools across a terminal, which let an orphaned
tool badge survive a turn the harness had already ended).
```

**After (lines 464-476):**
```
A current terminal observation closes the turn, records its terminal
attention verdict, and drops every open tool by construction (revised
2026-09-14 — a terminal observation and an open tool can no longer coexist
in a session's tracked state; a prior revision of this rule preserved open
tools across a terminal, which let an orphaned tool badge survive a turn
the harness had already ended). The terminal verdict is the attention kind
from the observation if present, or `None` for an ordinary close; this
verdict replaces any prior verdict entirely and is stored for display
only while the session remains idle — the next turn start drops it by
construction.
```

**Code grounding:**
- `apply_observed_turn`, lines 997-1013: Sets `new_verdict = attention.map(|kind| (kind, status_since))` and transitions `phase = Phase::Idle { verdict: new_verdict }`
- `machine.rs` lines 1002-1012: Verdict replacement is wholesale — the map reads and replaces the entire `Phase::Idle` variant
- `on_turn_started`, line 1031-1033: A new turn start transitions back to `Phase::Running`, dropping `verdict` by type

**[REVIEW: ...] markers:**
- No pre-existing [REVIEW] markers in R4 remainder were touched or resolved.

---

## `docs/specs/dashboard/overview.md` — R3.4

**What changed:**
- Lines 169-173 ("While a turn evidenced...") minor clarification of phrasing while preserving the critical EventStarted basis distinction.

**Before (lines 169-173):**
```
While a turn evidenced by a real start event or a tool remains open,
agentgrid publishes a complete synthetic
snapshot every 30 seconds, at most once per eligible session per interval.
```

**After (lines 169-173):**
```
While a turn evidenced by a real start event remains open, or while an
open tool call exists, agentgrid publishes a complete synthetic
snapshot every 30 seconds, at most once per eligible session per interval.
```

**Code grounding:**
- `SessionState.heartbeat_eligible`, lines 431-440: Heartbeat eligibility is `event_started_turn_blocks || self.blocking_tool_exists(now)` (line 439). The first condition (lines 432-438) checks specifically for `TurnBasis::EventStarted(_)` — a `FirstObservedOpen` REST observation does NOT establish heartbeat eligibility on its own.
- `machine.rs` lines 425-427 (docstring): "A real turn-start event or open tool establishes a synthetic freshness lease. A REST-only `FirstObservedOpen` turn does not: the observation proves state at its source timestamp, not continuing execution now."
- This qualifier ("evidenced by a real start event") is essential to distinguish from the next paragraph in R3.4 (lines 179-182): "A REST observation that reports a turn open does not by itself establish a heartbeat lease: it preserves the source's own update time until a real turn/tool event arrives."

**[REVIEW: ...] markers:**
- No pre-existing [REVIEW] markers in R3.4 were touched or resolved.

---

## `docs/specs/dashboard/claude.md` — R17

**Status:** No changes required.

R17 describes the Claude adapter's completeness boundary and transcript-reading policy. It uses accurate external-behavior language ("open turns and tools still receive... heartbeat") without claiming internal structure. The internal Phase containment is not a concern for R17's documented scope (completeness limits and authenticated end-to-end evidence).

**[REVIEW: ...] markers:**
- Lines 638-650: Existing [REVIEW: OPEN] marker about `TeammateIdle` and authenticated lifecycle evidence remains unchanged. This marker is not answered by Phase enum changes (it concerns hook event ordering and authentication, tracked separately in R17's live-proof phase).

---

## Reconcile-sweep and heartbeat text

**Confirmation:** No text about the periodic REST reconcile sweep, the heartbeat loops, or their planned removal (Invariant 4 territory) was added or changed. These remain untouched as required.

---

## R1.7 (staleness)

**Status:** Reviewed, no changes required.

R1.7 (lines 295-339) describes staleness policy and when synthetic heartbeats are eligible. Its language about "a turn evidenced by a real start event, or an open tool" correctly describes observable behavior. The internal Phase representation is not part of R1.7's scope.

