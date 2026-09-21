# Liveness lease implementation — PLAN

status: active
touches: none
operates in: source
run branch: feat/liveness-lease
source design: `tasks/2026-09-10-liveness-lease-implementation.plan.md` (closed after
multi-round adversarial review; spikes copied into the run dir at
`spikes/spike_claude_invariants.py` and `spikes/spike_opencode_lease.py` (were
`/tmp/...`, not durable — copied 2026-09-10 before execution) are the
authoritative behavioral reference — read before any task touching lease logic.
Exact property count/names to be enumerated by the advisor per-task in each
Review Frame, not assumed from the source plan's prose.)

## Boundaries (what this run is)

- A 45-minute `MAX_LIFETIME` lease bound on tool and turn liveness tracking,
  shared by both harnesses, replacing the unbounded "fresh indefinitely" defect
  documented in `docs/specs/dashboard/overview.md` R3.4 / `claude.md` R17.
- The two-field split (`last_activity_at` broad-renewal vs
  `last_semantic_change_at` narrow-renewal) implemented with the single-write-site
  discipline the design specifies.
- Expiry that revokes eligibility without mutating `open_tools` or asserting
  completion (honest-unknown), with the `last_updated` display fallback on
  revocation.
- Claude-side tombstones for reordered `PostToolUse`/`PreToolUse` (TTL 5s).
- Opencode-side: `last_activity_at` write site in `Fence::accept_sse`; silence-
  timeout as a third resync trigger through the *existing*
  `begin_detail_refresh`/`can_commit_detail` pair; `ClosedNow` clearing
  `open_tools`; `OpenNow` basis-preservation kept as-is.
- GC-at-turn-boundary as non-load-bearing hygiene only.
- Spec sync (`overview.md` R3.4, `claude.md` R17, `interactions.md` R7.2 — the
  R7.2 item is a clarifying note that lease revocation is not "the next
  accepted real event," not a behavior change: current R7.2 text and its two
  existing consumers already do the right thing, per the source plan's own
  concession) and `CONTRACT`/`GUARANTEES`/`EXPECTS` blocks in every touched
  module, landed in the milestone that touches that module (not deferred to
  a follow-up milestone — repo `CLAUDE.md` convention).
- Rust tests porting every named property from both spikes.

## Out of scope

- Re-deriving `MAX_LIFETIME` from real telemetry (source plan: data is not yet
  recoverable for either harness; tracked separately).
- The Claude receive-path tracing gap and `run_reconcile_sweep` span coverage
  (source plan: owned by session `opencode-mcp-b1`, not blocking this task) —
  already landed in commit `3d2d7b1` on `main` before this run started.
- `session_id`/`session_key` on `state_transition` records — already landed in
  the same commit `3d2d7b1`, committed before this run branched.
- `make install` to pick up the rebuilt hook helper — operational step, not code.
- Confirming the original screenshot's specific incident — the design is
  justified independently (R3.4/R17 contradiction provable by inspection).

## Ground truth

- `CLAUDE.md` (repo root) — build/test/lint commands, spec R-number convention,
  `CONTRACT` block convention, domain language.
- `docs/specs/dashboard/` — overview.md, claude.md, interactions.md (specs this
  run edits).
- `crates/dashboard/src/session_state/machine.rs`,
  `crates/dashboard/src/session_state/registry.rs`,
  `crates/dashboard/src/session_state/publication.rs`,
  `crates/dashboard/src/opencode/mapper.rs`, `crates/dashboard/src/opencode/mod.rs`,
  `crates/dashboard/src/claude/mod.rs`, `crates/dashboard/src/claude/listener.rs`,
  `crates/dashboard/src/shell/live.rs`, `crates/dashboard/src/shell/app.rs`.

## Milestones

Recut after advisor review (2026-09-10): the original M1/M2 split both touched
`session_state/machine.rs` and both claimed part of the single-write-site
discipline, so neither milestone was independently accountable for the
invariant that matters most (`heartbeat_tick` never writes `last_activity_at`).
M1 now owns the complete shared lease mechanism, provable by driving the
machine directly; M2 owns only what is genuinely Claude-adapter-specific.

**Prerequisite task (before M1, bare/unreviewed by refine-loop, advisor-reviewed
as a document instead)**: `spike-properties.md` — a prose inventory of every
property proven by `spikes/spike_claude_invariants.py` and
`spike_opencode_lease.py`, one entry per property (stable id, behavioral
assertion, harness, owning milestone, source plan's wording where it names
one). Must call out explicitly: any spike property the source plan's design
narrative never mentions, and any plan-named property the spike does not
actually prove. Reading/writing only, touches no Rust. Advisor's own finding:
a grep count came back 12/5 against the plan's claimed 13/2, so the list
cannot be assumed from prose and must be written down and reviewed before it
becomes every reviewed task's test-coverage authority. The advisor reviews
this document (not the spike code) before M1 starts; once approved, Review
Frames cite it by property id instead of the advisor re-deriving the list.

- **M1 — Complete shared lease mechanism.** Two-field split
  (`last_activity_at` + `last_semantic_change_at`), `MAX_LIFETIME=45min`,
  tool/turn lease bases, expiry-without-mutation of `open_tools`, **both**
  write sites (Claude's inside `SessionMachine::apply()`, opencode's at
  `Fence::accept_sse`'s success path) with `heartbeat_tick` structurally
  excluded from writing `last_activity_at`, `last_updated` fallback to
  `last_semantic_change_at` on revocation, GC-at-boundary hygiene (non-load-
  bearing). Lands in `session_state/machine.rs` and `opencode/mapper.rs`'s
  `accept_sse`. `CONTRACT`/`GUARANTEES`/`EXPECTS` blocks for both touched
  modules land here. Rust tests for every spike property this milestone's
  behavior covers (enumerated per-task by the advisor's Review Frame, not
  assumed).

  **T01 (done, commit `71e8f28`) exit criterion superseded 2026-09-10 —
  milestone reopened, not signed off.** Original bar ("driving the machine
  directly must show the lease expiring") was satisfiable without the
  underlying defect being fixed: `category()`/`displayed_last_updated()`
  are correct but called nowhere in production; `attention()` (the actually
  published `AttentionState`) never consults them; `heartbeat_tick_inner`
  republishes a frozen cached projection gated by a boolean set once at the
  last real event and never re-evaluated by time. See `decisions.md`
  (2026-09-10, "M1 exit criterion re-cut"). New exit bar: a session that
  goes fully silent stops being published as `Running` within
  `MAX_LIFETIME`, demonstrated through the actual republish path, not by
  driving the machine directly.

  **Scoping fork resolved 2026-09-10 (see `decisions.md`).** The narrow
  fix — stop synthetic republication once expired — is a complete defect
  fix on its own terms, because `overview.md` R3.4 makes `W` the sole
  screen-presence authority independent of the `AttentionState` badge: a
  session simply ages off the active display once its snapshot stops being
  younger than `W`, regardless of label. This does **not** require
  extending the public `AttentionState` enum. Split into two tasks, both
  inside M1:

  - **T01b** (scope: `registry.rs`, `publication.rs`; `machine.rs` only for
    new `pub(crate)` pure-read query methods — `attention()`/
    `AttentionState` explicitly untouched). Revised exit bar: a fully
    silent session stops being synthetically republished within
    `MAX_LIFETIME`, and its published `last_updated` falls back to
    `last_semantic_change_at` via one corrective final publication (rule
    5), so the tile ages off screen at `max(MAX_LIFETIME, W)` rather than
    `MAX_LIFETIME + W`. Two hard constraints, both mandatory in the
    contract: (1) re-derivation on the republish path is a pure read of
    `now` against already-stored state — no mutable `SessionMachine`
    access, no `last_activity_at` write site on that path (scheduler
    mutation via `heartbeats.forget` is fine); escalate to the advisor
    rather than deciding unilaterally if mutation seems unavoidable. (2)
    the corrective publication's only delta from its predecessor is
    `last_updated` — `shell/app.rs`'s `differs_ignoring_last_updated` (a
    whole-snapshot equality check excluding only `last_updated`) must not
    return `true` for it, or a dismissed tile (R7.2) un-dismisses itself on
    a synthetic tick with zero real activity. Contract:
    `contracts/T01b-heartbeat-liveness-wiring.md`, sealed and dispatched
    2026-09-10.
  - **T01c** (not yet contracted): owns the new `AttentionState`
    variant(s) (Stale/Unknown) and every exhaustive match that needs a new
    arm — a materially bigger, crate-wide change, its own task. In scope
    for this run (not new product surface): the source design names it
    directly, four M1 spike properties (INV2, SCN1, SCN2, T2) are stated
    in terms of category reporting Stale/Unknown, and M4 is contracted to
    document "Stale is correct behavior" — false text if no Stale exists.
    If genuine visual-design judgment (new colour/badge treatment) turns
    out to be needed, stop and bring it to the user — that part would be
    new product surface. Carries constraint 2 with more force than T01b's:
    T01c is the task that deliberately changes `AttentionState` on a
    synthetic tick with zero real harness activity — the dismissal test is
    a first-class acceptance item there, not an echo of T01b's.

  **M2 and M3 stay blocked until T01b's design lands** — M3's
  silence-timeout resync is itself a timer-driven expiry mechanism and
  must hang off whatever T01b builds rather than invent a parallel clock.

  **M1 SIGNED OFF, 2026-09-10 (advisor).** T01 (`71e8f28`) built both write
  sites and the single-write-site invariant; T01b (`f3e0d0a`) made the lease
  reach the actual republish path (revised exit criterion met); T01c
  (`40a1d97`, plus Residual 1's standalone `6c04ac2`) made the badge honest
  via a render-time demotion sharing one liveness judgment across
  `category()`, `attention()`, and `reclassify()`. Two records required at
  close, per advisor:
  1. **GC-at-turn-boundary hygiene — confirmed implemented, not dropped.**
     `SessionState::gc_expired_tools` (`machine.rs:400`) is called from both
     genuine turn-boundary events: `on_turn_started` (`machine.rs:847`) and
     `on_turn_ended` (`machine.rs:1008`). Verified directly by the conductor
     2026-09-10, correcting an assumption in the advisor's own sign-off
     message that it had no evidence of landing — it landed in T01.
  2. **`OpenNow`/`idle_via_event` gap — not fixed, pinned by a test, owner
     named.** `apply_observed_turn`'s `OpenNow` branch never resets
     `idle_via_event`; T01c made this display-reachable for the first time
     (see T01c's gate report). Carried into T03 as hard constraint 5 (a
     `deferred.md` entry plus a pinning test), rather than left as only a
     vague-ownership code comment — see `contracts/T03-opencode-silence-
     resync.md`.
- **M2 — Claude-adapter-specific.** Tombstones (TTL 5s, `tool_use_id`-keyed,
  reordered `PostToolUse`/`PreToolUse`); duplicate-hook-event handling as a
  code comment (detectable via `tool_use_id` match, not currently excluded,
  deliberately). Depends on M1. `CONTRACT` blocks for touched Claude modules
  land here. Rust tests for remaining Claude spike properties.

  **Scope shrink, recorded 2026-09-10 (advisor-flagged, conductor-confirmed
  before drafting T02):** the original bullet also listed "Stale/Unknown
  degrade selection (never straight to `Idle`)" as Claude-specific work.
  T01c already delivers this, harness-agnostically: `shell::reclassify`'s
  `MAX_LIFETIME`-driven demotion operates on the shared `LivenessBasis`
  carried in every `AttentionState::Running`, with no harness branching
  (T01c's own contract forbids branching on which harness produced the
  event) — it already covers Claude sessions identically to opencode's.
  Drafting a separate Claude-specific degrade path in M2 would duplicate
  `reclassify`'s judgment, exactly the "two things that must agree, nothing
  enforces it" failure this run has been naming throughout. M2 is therefore
  tombstones + the duplicate-hook-event comment only — the degrade bullet is
  removed, not silently dropped: it was delivered by T01c, not by M2.
- **M3 — Opencode-adapter-specific.** Silence-timeout as third resync trigger
  through the *existing* `begin_detail_refresh`/`can_commit_detail` pair
  (never an ad hoc REST-apply path); `ClosedNow` clears `open_tools`;
  `OpenNow` basis-preservation confirmed unchanged. Depends on M1,
  independent of M2. `CONTRACT` blocks for touched opencode modules land
  here. Rust tests for both opencode spike properties. **Carries forward
  from decisions.md (2026-09-10):** the resync trigger's code comment must
  state that it is what keeps M1's receipt-time lease basis at `accept_sse`
  safe — the coupling is load-bearing, not incidental, and a future
  simplification of the resync path must not unpick it silently.
- **M4 — Cross-cutting spec narrative and final verification.**
  **Standing caution, advisor-directed 2026-09-10, put first because it
  governs every other bullet below: the source design plan is not a
  transcription source for M4's spec text.** Three confirmed instances where
  the plan describes an intent the implementation improved on or narrowed,
  not what got built — a task told "sync the specs" against the plan alone
  will transcribe the plan's framing, and review will pass it because it
  matches the plan, not because it matches the code:
  1. The plan frames Claude's Stale/Unknown degrade as harness-specific;
     the build made it harness-agnostic (`shell::reclassify`, shared
     `LivenessBasis`, no branching) — see M2's scope-shrink note above.
  2. "Stale under an unknown open tool or turn is correct behavior, not a
     bug" is now only half true — the published badge can show `Idle` for a
     genuinely `Stale` session in one documented case (T01c residual 2,
     `deferred.md`, `delivery-profile.md` v4). See the requirement already
     recorded further below in this bullet.
  3. Opencode's `accept_sse` lease basis is local receipt time, not event
     time, by necessity — a deliberate asymmetry with Claude's basis, not an
     oversight (`decisions.md`, "opencode receipt-time lease basis").
  `overview.md` R3.4 (bound value, estimate label, revision trigger,
  worst-case-latency formula), `claude.md` R17 (remove the "fresh
  indefinitely" framing), `interactions.md` R7.2 (clarifying note only — no
  behavior change; current text and both its consumers already handle
  revocation correctly), Stale-is-correct documentation note. Final
  `make build && make test && make clippy && make fmt`. Depends on M2 and M3.
  **Carries forward from decisions.md (2026-09-10):** one to two sentences
  next to R3.4 (the bound's own definition, not `client.md`'s general
  freshness rule) stating that opencode's lease basis is local receipt time
  by necessity (no per-frame emission timestamp exists), the resulting error
  is bounded and errs late rather than early, and this is safe only because
  M3's fenced resync queries the server instead of asserting on the basis.
  M2's and M4's Review Frames also get a documentation-accuracy check:
  the word "verified" must not appear for `tool_use_id` reuse (see
  `deferred.md` — CLAUDE-T5B) — state it as an assumption with its
  consequence.
  **Carries forward from T01c's escalation ruling (advisor, 2026-09-10,
  required — an explicit M4 acceptance item, not folded into general
  spec-sync):** the "Stale-is-correct" documentation note above must state
  plainly that the *published badge* can show `Idle` for a genuinely
  `Stale`/unknown session in one specific, documented case (see
  `deferred.md`, "A session with no open turn whose only open-tool residue
  has independently expired... can publish `AttentionState::Idle`") — the
  machine's own judgment is honestly `Stale` in that case; the badge is not.
  Writing only the aspirational sentence ("Stale under an unknown open tool
  or turn is correct behavior, not a bug") without this qualification would
  itself be a spec-overstates-implementation defect, the same shape R3.4's
  original contradiction was — M4's Review Frame must check for this
  specifically, not assume the general spec-sync pass catches it.

## Decomposition

| id | milestone | topology | gate | dependencies | status |
|---|---|---|---|---|---|
| T00 | prereq | pipeline (before M1) | artifact-read (bare) | none | done — PASS 2026-09-10 |
| T01 | M1 | pipeline (only M1 task) | report-only (refine-loop) | T00 | contract sealed, Review Frame signed off 2026-09-10 — dispatching |
| T01b | M1 | pipeline (inside M1, after T01) | report-only (refine-loop) | T01 | gate PASS, commit f3e0d0a |
| T01c | M1 | pipeline (inside M1, after T01b) | report-only (refine-loop) | T01b | gate PASS, commits 6c04ac2 + 40a1d97 |
| T03 | M3 | pipeline (only M3 task so far) | report-only (refine-loop) | M1 (signed off) | contract sealed, Review Frame signed off 2026-09-10 — dispatching |

M2 (T02) and M3 (T03) are independent of each other but both depend on T01;
per `operates in: source`, they still run serially (shared Cargo build) —
M3 decomposed and dispatched now that M1 has signed off; M2 decomposed
separately when picked up. M4 (T04) decomposed after M2/M3 gate.

## Roles (run config)

| Role | Binding | Notes |
|---|---|---|
| advisor | ask_opus | persistent, named `advisor` |
| runner | coder | reads `refine-loop`, spawns implementer/reviewer, one per reviewed task |
| implementer | coder | per refine-loop |
| reviewer | coder | separate spawned instance from the implementer each task, per refine-loop |
| bookkeeper | clerk | persistent, named `bookkeeper`, seeded from `references/bookkeeper.md` |

Bindings confirmed with the user (2026-09-10): advisor on Opus; runner,
implementer, reviewer, and bookkeeper on the environment's Coder/Clerk agent
types.

## Git policy

- Run branch `feat/liveness-lease`, created off `main` at `3d2d7b1` (the
  prerequisite commit above). Never work on `main` directly.
- Default commit policy: the runner commits its task at refine-loop pass
  (`T##: <summary>` + gate report in the tree); bare tasks and milestone
  artifacts are committed by the bookkeeper from explicit paths/message the
  conductor dictates.
- `operates in: source` — tasks run serially in the main worktree (no
  per-task workspace isolation); M2/M3 are independent of each other but
  share the Cargo build, so no two tasks build/test concurrently in this
  tree.

## Run log

| date | event | stage | milestone | session |
|---|---|---|---|---|
| 2026-09-10 | session start | scoping | — | 1 |
| 2026-09-10 | SCOPING gate PASS | decomposition | — | 1 |
| 2026-09-10 | T00 gate PASS | decomposition | prereq | 1 |
| 2026-09-10 | decomposition complete, T01 dispatched | execution | M1 | 1 |
| 2026-09-10 | T01 gate PASS, commit 71e8f28 | milestone | M1 | 1 |
| 2026-09-10 | T01b contract sealed and dispatched | execution | M1 | 1 |
| 2026-09-10 | T01b gate PASS, commit f3e0d0a | milestone | M1 | 1 |
| 2026-09-10 | advisor: T01b approved, M1 held pending T01c (not yet written) | milestone | M1 | 1 |
| 2026-09-10 | T01c contract v3 sealed (render-time redesign, advisor Review Frame signed off), dispatched | execution | M1 | 1 |
| 2026-09-10 | T01c gate PASS, commits 6c04ac2 + 40a1d97 | milestone | M1 | 1 |
| 2026-09-10 | M1 SIGNED OFF (advisor); GC-at-boundary confirmed implemented; OpenNow/idle_via_event gap carried to T03 | milestone | M1 | 1 |
| 2026-09-10 | T03 contract sealed (resync-repetition bound, FirstObservedOpen + OpenNow/idle_via_event acceptance items), Review Frame signed off, dispatched | execution | M3 | 1 |
| 2026-09-10 | T03 escalated (pass 1, no commit; working tree dirty for inspection) | escalation | M3 | 1 |
| 2026-09-10 | T03 escalation resolved (v2 contract: owns list + run_heartbeat_loop consumer wiring, constraints 6/7 added, constraint 4 reopened), resuming fix-and-reverify | execution | M3 | 1 |
