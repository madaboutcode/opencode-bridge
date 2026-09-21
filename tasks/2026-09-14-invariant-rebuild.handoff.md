# Invariant rebuild — handoff

Provenance: session 2026-09-14, continuing from
`tasks/2026-09-14-liveness-lease-invariant-rebuild.handoff.md`.

## What was done

Replaced the flat `SessionState` struct (independent `turn: Turn` +
`open_tools: HashMap`) with a two-variant `Phase` enum (`Idle`/`Running`).
`open_tools` exists only inside `Phase::Running` and is dropped by
construction on any Idle transition. Orphan tools and correlated waits are
structurally impossible.

Three commits on `feat/liveness-lease`, ahead of `40a1d97` (Design A's last commit):

| Commit | What |
|---|---|
| `76791fd` | Phase enum containment. `open_tools` only inside Running. TurnEnded/ClosedNow/TurnStarted all drop tools by construction. Correlated waits cleared on all Idle transitions. `gc_expired_tools`, `close_if_nothing_blocks`, `retire_uncorrelated_wait` deleted (dead under containment). MAX_LIFETIME reduced to 10 min. |
| `79a06e0` | Per-session liveness timeout. OpenCode passes `None` (no timeout — trust SSE). Claude passes `Some(10 min)`. `AttentionState::Stale` added as visible display state. Stale = lease expired, tools preserved, honest "we don't know." OpenCode never reaches Stale. Threaded through mosaic view layer. |
| `d3b358f` | Stale tile body shows "stale for Xm" in gray instead of action history. |

All tests pass (801 across workspace). Build, clippy, fmt clean.

## User decisions made this session

- **Candidate A** (type-enforced containment via Phase enum) — chosen over clearing discipline, event-sourcing, and REST-primary
- **NeedsAttention is orthogonal**, not a phase variant — a session can be simultaneously Running and needing human input
- **Claude PID probing**: out of scope
- **Epoch mechanism** (Invariant 2): deferred — containment handles the structural cases, epoch would prevent transient cosmetic issues only
- **MAX_LIFETIME**: 10 minutes for Claude, none for OpenCode
- **OpenCode**: no timeout while SSE is connected — trust the transport, don't reconcile on silence
- **Stale display**: "stale for Xm" in gray, simple and honest

## What is NOT done

- **No PR created.** Branch `feat/liveness-lease` has 8 commits ahead of main (5 from Design A + 3 from this session). May want to squash or organize before PR.
- **Stale visual treatment is placeholder.** Color = `TEXT_DIM` (gray), glyph = `"?"`. CLAUDE.md says new visual states need a real-terminal spike. A prototype exists at `tmp/stale-visual-spike.html` (4 options explored; user chose "stale for Xm" text approach over stripe/amber/ghost).
- **Design task files untracked.** `tasks/2026-09-14-invariant-rebuild/` contains the design artifacts (model, scenarios, candidates, design.md, scenario tree). Not committed.
- **Old task files untracked.** `tasks/2026-09-10-liveness-lease/` (Design A docs) still untracked.
- **T03 stash.** `stash@{0}` holds T03's inert silence-resync diff (stashed, not dropped). Can be dropped — the invariant rebuild replaces it entirely.
- **Spec updates.** `docs/specs/dashboard/client.md` R4 line 464 (the rule that forbade REST observations from clearing tools) is formally struck by the design but not yet edited in the spec file. `overview.md` R3.4's heartbeat description is also outdated (heartbeats still exist but only for Claude, and Stale replaces the old Idle demotion).
- **Two incidental `cargo fmt` changes** in `claude/mapper.rs` and `shell/app.rs` are committed in `79a06e0` — pre-existing format drift, not feature code.

## Repository map

- `tasks/2026-09-14-invariant-rebuild/design.md` — the design (transition table, data model, contracts)
- `tasks/2026-09-14-invariant-rebuild/design-scenarios.md` — scenario search + challenge findings
- `tasks/2026-09-14-invariant-rebuild/design-scenarios-tree.md` — exported dtree (186 nodes)
- `tasks/2026-09-14-invariant-rebuild/design-candidates.md` — 4 candidates evaluated, A chosen
- `tasks/2026-09-14-invariant-rebuild/design-model.md` — problem model + facts table
- `tmp/dtree/20260914-*.tree.json` — two decision trees (problem space + silence analysis)
- `crates/dashboard/src/session_state/machine.rs` — primary target (Phase enum)
- `crates/dashboard/src/snapshot.rs` — LivenessBasis carries per-session timeout
- `crates/dashboard/src/shell/reclassify.rs` — Stale surfacing at render time
- `crates/dashboard/src/mosaic/block.rs` — Stale tile body rendering

*Freshness: 2026-09-14.*
