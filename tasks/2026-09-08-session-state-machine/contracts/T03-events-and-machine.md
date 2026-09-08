# T03 — canonical event model and reducer

**Contract version** — 1

**Context** — goal: the closed canonical event union (`session_state/events.rs`)
and the per-session reducer (`session_state/machine.rs`) that becomes the
single owner of turn/tool lifecycle, attention precedence, and
activity/publication markers · who uses it: `session_state::registry`
(T04, next task) and, later, both adapters' private mappers (T05 claude,
T06 opencode) · scale: one `SessionMachine` per admitted session, ordinary
concurrency ~8, hard bound 1,024 (registry-enforced in T04) · criticality:
load-bearing — every later task in M2-M4 builds on this reducer's
correctness; a defect here propagates to both adapters.

**Delivery profile** — `tasks/2026-09-08-session-state-machine/delivery-profile.md` version 1 · task override: none

**Boundaries** — owns: `crates/dashboard/src/session_state/` (new module:
`mod.rs`, `events.rs`, `machine.rs`, plus their `*_tests.rs` files) and the
one-line `pub mod session_state;` addition to `crates/dashboard/src/lib.rs`
(do not otherwise edit `lib.rs`'s existing module doc comment or exports).
Must not touch: `crates/dashboard/src/claude/**`, `crates/dashboard/src/opencode/**`,
`crates/dashboard/src/adapter.rs`, `crates/dashboard/src/snapshot.rs` — no
adapter wiring in this task, `session_state` types stand alone.
`session_state/registry.rs` and `session_state/publication.rs` are T04's
files; do not create them (an empty `mod.rs` placeholder for them is not
needed — T04 creates its own files and extends `mod.rs`'s declarations).

**Conventions** — `make build && make test && make clippy && make fmt` must
pass (project CLAUDE.md). Every module gets a `CONTRACT` doc block
(GUARANTEES / EXPECTS / FAILURE BEHAVIOR / DOES NOT / KNOWN LIMITATIONS) —
follow the existing shape in `crates/dashboard/src/claude/{hook.rs,wire.rs}`.
Core/shared code never sees raw harness wire format (project CLAUDE.md,
"Constraints") — `events.rs`/`machine.rs` must not import or reference
anything from `claude::` or `opencode::`. Every `GUARANTEE`, `EXPECTS`
violation, and failure behavior gets a test (project CLAUDE.md, "Testing").

**Skills to read and apply** — `software-design`, `code-quality`, `writing-unit-tests`

**Acceptance — done when**

1. `session_state::events` defines a closed `CanonicalEvent` union per
   design §8.3/§5.1/§5.3, covering: `SessionStarted`, `SessionObserved`
   (explicit `Keep`/`Set`/`Clear` field operations, closed observed-turn
   union `NoTurnFact`/`OpenNow`/`ClosedNow`), `TurnStarted`, `ToolStarted`,
   `ToolProgressed`, `ToolFinished`, `HumanAttentionRequested`,
   `HumanAttentionResolved`, `TurnEnded`, `SessionEnded`. Every variant
   carries only provider-neutral IDs, bounded/rendered content, an opaque
   `SessionKey`, and optional facts — no raw wire types, no unbounded
   strings.
2. `session_state::machine::SessionMachine` holds the §5.1 state shape
   (`turn`, `open_tools: Map<ToolId, OpenTool>`, `active_human_wait`,
   `terminal_attention`, `current_action`, bounded `recent_actions` ring,
   file/prompt/text facts, `activity_revision`, `last_semantic_change_at`,
   `last_emitted_update_at`, `next_heartbeat_due`) and reduces one
   `CanonicalEvent` at a time into a `Transition` (§6.1 shape: `target`,
   `activity_revision`, `activity_advanced`, `semantic_change`,
   `publication: Silent | Snapshot(complete projection) | Gone`).
3. Attention precedence (§5.2): active human wait -> `NeedsYou`; else any
   open tool -> `Running`; else open turn -> `Running`; else stored
   terminal attention or existing `Idle`. The reducer never inspects a
   tool name; `NeedsKind` is carried on the event.
4. Event rules match §5.3 exactly for each variant listed there (turn
   open/close independence, ID-keyed parallel tool starts/terminals,
   one-active-wait invariant with the single new-correlated-supersedes-
   uncorrelated exception, same-ID coalescing with primary-text-never-
   downgraded, `TurnStarted`/`TurnEnded` uncorrelated-wait retirement,
   `HumanAttentionResolved`'s exact-ID-only clearing with no ordering
   fallback, `current_action` untouched by tool/turn terminals and
   rotated only by the next tool start).
5. `MAX_OPEN_TOOLS_PER_SESSION = 64` (§5.5) is enforced in `machine.rs`:
   the 65th open start on one session is rejected without evicting an
   existing tool, produces a bounded diagnostic (not a panic, not a
   partial snapshot), and terminals for retained IDs still apply.
6. §5.4 activity/publication markers are distinct and independently
   correct: `activity_revision` advances exactly once per accepted
   `ExternalEvent` (even when semantically refused/no-op) and only on a
   changed `ExternalObservation`; `last_semantic_change_at` updates only
   on real semantic change; `last_emitted_update_at`/heartbeat scheduling
   fields are set by the reducer's output but the scheduler itself is
   T04's — this task only guarantees the reducer computes and exposes the
   correct `next_heartbeat_due` transition (set/cancel), not the timer
   loop.
7. Every reducer-scope scenario in design §11.2 has a passing unit test in
   `machine_tests.rs`, specifically: parallel tools a/b independent
   terminals and whole-turn-terminal-closes-neither; human tool creates
   one open tool plus one wait and projects `NeedsYou`; uncorrelated wait
   alone sets no heartbeat eligibility while a separate open lifecycle
   still does; `TurnStarted`/`TurnEnded` retire an uncorrelated wait
   without closing tools, new correlated request supersedes an existing
   uncorrelated wait; same-ID coalescing preserves primary text/kind, a
   genuinely different or unprovable second wait preserves the first and
   returns an overlap diagnostic; `ToolFinished` closes only its own tool
   and clears the wait only on matching tool ID; observed-open turn
   preserves an existing exact-start basis and doesn't restart on
   identical polls, an observed terminal closes only the turn, a
   failed/unknown observed field keeps prior state, explicit absence
   clears it; `HumanAttentionResolved(a)` clears only a wait correlated to
   `a`, leaves tool `a` open, is a no-op for mismatched/uncorrelated;
   activity-revision/semantic-change-time/publication-freshness stay
   independently correct per the rules above; malformed/unknown-terminal/
   duplicate/second-wait/65th-tool-start cases each advance revision at
   most once while preserving or correctly refusing semantic state;
   `SessionEnded` returns `Gone` in the `Transition` (registry-side
   machine removal is T04's, not tested here); `current_action` survives
   tool/turn terminals and is rotated only by the next tool start.
   (Explicitly out of this task's test scope: Claude/OpenCode prompt
   correlation — mapper-private, T05/T06; heartbeat scheduler firing and
   sink enqueue — T04's `publication.rs`; `MAX_SESSION_MACHINES` admission
   — T04's `registry.rs`; OpenCode name-fragment bounds — T06-private.)
8. `make build && make test && make clippy && make fmt` pass on the run
   branch.

**Gate** — report-only (refine-loop)

**Dependencies** — none (M1 is complete; this is the first M2 task)

## Review Frame

**Context:** Canonical event union and per-session reducer — the single owner of turn/tool lifecycle, attention, and activity markers. Load-bearing for every later task in M2-M4; a defect here propagates to both adapters.

**Expectations:** Closed union matches design section 4 exactly — no harness-specific variants, no unbounded fields. Reducer rules match section 5.3 event-by-event: independent turn/tool close, ID-keyed parallel tools, one-wait invariant with the correlated-supersedes-uncorrelated exception, exact-ID-only resolution. Section 11.2 scenarios each have a test. Deferred items 1-4 are not acceptance criteria. Do not request allocation tuning or performance optimization.

**Depth:** High. This is the heaviest task in the run with no room for process deviation. Focus review on: correctness of every section 5.3 rule, attention precedence (section 5.2), activity-revision/semantic-change/publication-freshness independence (section 5.4), and the 64-tool bound's rejection-not-eviction behavior. Cap depth on naming, style, and non-load-bearing concerns — a finding must identify a contract violation or a scenario from section 11.2 that fails.
