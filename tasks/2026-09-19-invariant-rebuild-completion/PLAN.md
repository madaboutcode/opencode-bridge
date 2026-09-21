# Invariant rebuild completion — PLAN

status: active
touches: none
operates in: source
run branch: feat/invariant-rebuild-completion
operating mode: source (single-developer local tool; no workspace isolation needed)
delivery profile: `delivery-profile.md` v1 (approved 2026-09-19 by Ajeesh — the
header's earlier "draft, awaiting approval" wording was stale; corrected
2026-09-21 against `delivery-profile.md`'s own status line and `decisions.md`)
source design: `tmp/state-tracking-invariants-design.md` (four invariants: Containment,
Monotonic Epoch, Authoritative Resync, Reactive Transport Liveness — zero sweeps,
zero heartbeats), refined into `tasks/2026-09-14-invariant-rebuild/design.md`
(read before any task touching session state or adapter liveness).

## Boundaries (what this run is)

- Invariant 2 (Monotonic Epoch): adapter-local epoch, incremented per turn
  start, stamped onto ingested events before they reach shared core; stale
  events discarded at ingress. One milestone, both harnesses together — not
  split by harness (advisor ruling: splitting forces the shared core to
  tolerate stamped and unstamped events concurrently, a worse seam than the
  one being removed).
- Invariant 3 (Authoritative Resync — REST terminal observation closes all
  tool activity, not just the turn): status unknown until Reconciliation
  milestone determines whether Invariant 1's landed `ClosedNow` tool-clearing
  already subsumes it. Becomes its own milestone only if not subsumed.
- Invariant 4a (OpenCode reactive liveness): `GET /api/session/active`
  handshake on connect/reconnect, driven by SSE keepalive/disconnect
  detection, replacing `RECONCILE_INTERVAL`'s unconditional 60s sweep.
  Two-step deletion (advisor ruling, see Verification posture below) — the
  sweep is demoted to a non-state-mutating checker before it is deleted, not
  deleted directly.
- Invariant 4b (Claude reactive liveness): `kill(pid, 0)` PID liveness
  replacing the current 10-minute lease (`MAX_LIFETIME_MILLIS`,
  `session_state/machine.rs:312`) plus the 30-second synthetic heartbeat; T15
  verified the current value — the design doc's 45-minute figure predates it
  — gated on the live `$PPID` test in Reconciliation. Split from 4a —
  different mechanism, different dependency health, no shared code or
  failure mode.
- Sequencing: Invariant 2 lands before Invariant 4 (either half) — reordering
  risk is highest exactly when Invariant 4 replaces steady SSE trickle with
  reconnect-triggered bursts. The source design states no such ordering; this
  run closes that gap as a decision, recorded in `decisions.md`, not by
  re-authoring the design doc.
- Invariant 1 spec sync (`client.md` R4/R1.7 remainder, `overview.md` R3.4,
  `claude.md` R17) stays its own milestone item — not folded into
  Reconciliation or ridden along with another task (advisor ruling: unsynced
  spec for already-landed code is exactly the kind of small item that
  vanishes if not named).
- The folded-in `FirstObservedOpen` display fix (withhold duration, per the
  advisor's 2026-09-19 ruling) gets its own acceptance criterion and a named
  host task in whichever of Invariant 3/4a it lands in — not left as a
  someday-during-that-task intention.
- Falsification test per invariant, named in that invariant's contract before
  its implementer starts — the release bar's correctness claims (reordering
  safety, liveness) have no observable meaning without one. At Scoping
  altitude this means one sentence per invariant naming the observable
  phenomenon that would differ if the invariant were violated (not the test
  itself — that's Decomposition's job):
  - Invariant 1 — landed; spec sync only, no new claim to falsify.
  - Invariant 2 — **exception, not deferrable to Decomposition** (advisor
    ruling): reordering safety is invisible in the good case by
    construction: falsifying it requires *injecting* an out-of-order event,
    which requires a seam that lets a test do that. Milestone 0 must name
    both the observable phenomenon and the injection seam (or establish that
    none exists yet and design one) before Milestone 2 may enter
    Decomposition.
  - Invariant 3 — after a REST terminal observation, `open_tools` is empty.
    Directly checkable.
  - Invariant 4 (both halves) — the two-step-deletion divergence log
    (Verification posture, below) is itself the falsification instrument.

## Out of scope

- T03 (`tasks/2026-09-10-liveness-lease/`) — superseded, not resumed, not
  built on. Its `decisions.md`/`deferred.md` are read for failure modes only.
- Re-litigating whether the currently-documented spec (periodic/unconditional
  sweep) or Ajeesh's stated original intent (reconnect-triggered only) was
  "right" beforehand — this run resolves the disagreement by implementing
  Invariant 4 and syncing the spec to match, not by adjudicating which
  document wins.
- Multi-user, auth, privacy, or persistence reasoning — not this product's
  shape.
- Performance/scale beyond ~30 projects / ~120 sessions — bounded and
  observable by the only user; not engineered for beyond that.
- `make install` to pick up any rebuilt binary — operational step Ajeesh
  performs himself, not code this run produces.

## Why this run exists

Invariant 1 (Containment) already landed on `main` directly, outside any conductor
run: `76791fd` (Phase enum, open_tools only in `Running`), `45612b5` (verdict
moved into `Phase::Idle`), `06d1c65` (spec sync for the containment rewrite —
current HEAD). Invariants 2–4 were never implemented. The session working
toward them was interrupted mid-investigation on 2026-09-14
(`tasks/2026-09-14-invariant-rebuild.handoff.md`,
`tasks/2026-09-14-liveness-lease-invariant-rebuild.handoff.md`) and left three
unverified assumptions and no committed decision. Separately, T03
("opencode-silence-resync", `tasks/2026-09-10-liveness-lease/`) was built,
found inert in review, and never landed — it is superseded by this run, not a
dependency of it. `tmp/conductor/2026-09-10-liveness-lease.run-state.md`
still claims that run is active awaiting T03's v2 gate; it is stale and will
need reconciling (not yet done — flagged here, not fixed by this file).

## Already checked (2026-09-19, ad hoc, before this run existed)

- `GET /api/session/active` — the endpoint Invariant 4 Part B depends on for
  OpenCode's reconnect handshake — confirmed live against the real opencode2
  server: `curl` returns `200 {"data":{}}` when idle, matching the design's
  claimed shape exactly. This was the one previously-unverified assumption
  (`tasks/2026-09-14-liveness-lease-invariant-rebuild.handoff.md`'s
  "Invariant 4" item) that blocked proceeding; it is now resolved.
- Still unverified (source handoff's other two items, carried forward):
  epoch feasibility on Claude's side (no wire epoch/sequence field in R14's
  hook field table — an adapter-local epoch, not a wire-read one, is the
  likely answer, but not yet confirmed against the design's exact epoch
  rule), and Claude hook `$PPID` reliability (needs a live test: does it
  identify the Claude process itself, or a shell/tmux intermediary).

## Folded-in scope (advisor-reviewed, decided before Scoping)

`FirstObservedOpen`/`ObservedTurn::OpenNow` display fix: a REST-discovered
running session's displayed age currently uses REST-observation time as its
basis with no distinction from a real `EventStarted` basis — `docs/specs/
dashboard/client.md` R4's last scenario already requires the basis "not be
described as the actual turn start," but no spec file that owns rendered
content (`visuals.md`/`layout.md`) implements that constraint, and the code
doesn't either. Advisor's sharpened recommendation (2026-09-19, this run's
predecessor investigation): withhold the displayed duration entirely for a
`FirstObservedOpen` session rather than rendering a qualified `≥Nm` — a
qualified number still leaves same-connect-burst sessions showing identical
numbers, which is the actual reported harm (looks like a correlated freeze),
not just an honesty gap. Explicitly folded into this run's scope by user
decision (2026-09-19) rather than fixed standalone, since Invariant 4
changes how/when `FirstObservedOpen` sessions arise at all (handshake-only,
not every-60s-sweep) — decide its final shape as part of Invariant 3/4 work,
not before. Do not ship the qualified-`≥Nm` variant without checking back —
the advisor's read is that it doesn't remove the harm, only the letter-of-spec
violation.

Also folded in, not yet resolved, needs a `decisions.md` entry once Scoping
opens: `Message.time.created` (`crates/opencode-client/src/opencode.rs:129-131`)
is a real per-message harness timestamp that could produce a materially more
accurate `FirstObservedOpen` basis than either the current REST-observation-time
value or a withheld-duration display — R4 deliberately doesn't use it. Record
this as a promotion trigger (a future case where withholding/qualifying the
duration is judged insufficient and real precision is worth the extra REST
call), not as unstarted work.

## Ground truth

- Repo root `CLAUDE.md` — build/test/lint commands, spec R-number convention,
  `CONTRACT` block convention, domain language.
- `docs/specs/dashboard/` — `client.md` (R4, R1.7), `overview.md` (R3.4),
  `claude.md` (R17) — all four are named in the source design as needing
  amendment; `06d1c65` already partially updated `client.md` R4 and
  `visuals.md` R6.9 for Invariant 1 only.
- `crates/dashboard/src/session_state/machine.rs` — Phase enum (Invariant 1,
  landed); primary target for Invariant 2 (epoch).
- `crates/dashboard/src/opencode/mod.rs` — `run_reconcile_sweep`
  (`RECONCILE_INTERVAL = 60s`, unconditional, still present), `run_heartbeat_loop`
  — primary target for Invariant 4 Part B (OpenCode reconnect handshake
  replacing the periodic sweep).
- `crates/dashboard/src/claude/` — primary target for Invariant 3
  (PID-based liveness) and Invariant 4 Part A/4 (deleting Claude's synthetic
  heartbeat).
- `tasks/2026-09-10-liveness-lease/decisions.md`/`deferred.md` — what the
  discarded T03 approach found and why; skim for failure modes, do not build
  on them (per the Sept 14 handoff's own instruction, still valid).

## Milestones

0. **Reconciliation** (bare + investigation, no building). Determine
   Invariant 3's actual status against landed Invariant 1 code; confirm the
   epoch rule against Claude's R14 field table; run the live `$PPID` test
   (does it identify Claude itself, or a shell/tmux intermediary?); **name
   Invariant 2's observable phenomenon and its injection seam** (a test must
   be able to inject an out-of-order event — if no such seam exists in
   either adapter today, design one here; Milestone 2 may not enter
   Decomposition without this, advisor's blocking condition); reconcile
   the stale `tmp/conductor/2026-09-10-liveness-lease.run-state.md` and
   archive (never delete — untracked, contains unmined spike/contracts/gate
   evidence) the superseded `tasks/2026-09-10-liveness-lease/` tree, only
   with Ajeesh's explicit go-ahead. Owner: `clerk` for the archival, `coder`
   for the three fact-checks.
1. **Invariant 1 spec sync.** `client.md` R4/R1.7 remainder, `overview.md`
   R3.4, `claude.md` R17 — sync spec to landed containment behavior.
2. **Invariant 2 (Monotonic Epoch).** Both harnesses, one milestone.
   Falsification test named in the contract before implementation starts.
3. **Invariant 3 (Authoritative Resync)** — **skipped, 2026-09-19**: T01
   (`evidence/T01-invariant3-subsumption.md`) confirms it is already
   subsumed by Invariant 1's landed `Phase::Idle` transition on
   `SessionObserved(ClosedNow)`, unconditionally, on both REST paths
   (detail-refresh and sweep). See `decisions.md`.
4. **Invariant 4a (OpenCode reactive liveness).** Two-step deletion: sweep
   demoted to non-mutating checker (logs stderr divergence, doesn't write
   state) → Ajeesh runs it on his real setup for a window he chooses → zero
   under-reporting divergence → sweep deleted in a second, trivial commit.
   Not eligible for review-skipping under any triage (advisor's hard
   constraint — safety-net removal always gets a reviewer).

   **Spec-wording obligations carried into T13/T14 (advisor ruling, 2026-09-19
   resume):** T11's commit leaves `client.md` truthfully describing the sweep as
   still running (the sweep only becomes a checker at T13 and is deleted at
   T14). T13's contract must therefore require updating any
   state-mutating-sweep claim in `client.md` R4/R1.7 when the sweep becomes a
   non-mutating checker, and T14's must require removing the obsolete
   periodic-sweep wording when deletion lands. Milestone 6 is the final
   consistency audit, not the first sync point. When T13/T14 contracts are
   drafted, these obligations go into their acceptance criteria — they are why
   the spec text T11 lands is provisional in wording, not in behavior.

   **Mutating-writer constraint (advisor escalation disposition, 2026-09-19):**
   T11's Review Frame over-claimed its serialization proof. Serialization
   excludes concurrent old-SSE/new-SSE overlap, but does not by itself exclude
   *independent* writers; the sweep keeps mutating state until T14. T11's fix
   invalidates a pre-resync sweep baseline via an independent response
   generation (no `operation_seq` consumption), and that sets the rule for the
   rest of this run: **every retained writer must either share T11's ordering or
   have its pre-resync baseline explicitly invalidated.** Consequences:
   - T12 must not be dispatched on its sealed v1 frame — the advisor re-issues it
     to require a complete mutating-writer inventory (permission loop versus
     reconnect resync, live SSE, SSE detail refresh, the still-running sweep)
     plus explicit overlap reasoning.
   - T13 must not demote the sweep until it is truly non-mutating, and may remove
     sweep-owned mutation protection **by named owner only**. T14 removes the
     sweep plus any generation/fence used solely by it, preserving the
     independently owned detail-supersession guarantee (the SSE detail lane owns
     `begin_detail_refresh_at`/`can_commit_detail`, not the sweep).
   - The deferred single-session fetch-failure item's trigger moves to **before
     T13 begins**: demoting the sweep removes the only mutating fallback while a
     persistent per-session fetch failure blocks SSE resubscription. T13 must not
     start until that item is adjudicated — either persistent failure is shown to
     lie outside the supported server contract (assumption + rollback trigger
     recorded), or reconnect failure handling changes so one bad session cannot
     suppress all live attention signals.

   **`FirstObservedOpen` display fix — pulled out, shipped standalone ahead
   of this run (Ajeesh's decision, 2026-09-19, reversing the earlier fold-in
   after the advisor found the fold-in argument didn't hold: the fix is
   correct under both the current periodic-sweep regime and Invariant 4's
   reconnect-handshake regime — no actual dependency, only adjacency).** Not
   a Milestone 4a task. Acceptance criterion (advisor-specified, binding,
   unchanged by the pull-out): a `FirstObservedOpen`-basis session withholds
   its displayed duration entirely (renders as "running", no elapsed number)
   rather than showing a value derived from REST-observation/connect time.
   No qualified `≥Nm` variant without checking back with the advisor first.
   Covers the TUI render path; the `--json` DTO has no display-duration field
   at all, so the withholding is TUI-only and cannot be observed in the JSON
   stream (read-only investigation, 2026-09-21 — `json_stream/dto.rs` carries
   `last_activity_age_secs`, a different quantity, and nothing else). The
   earlier 'covers the `--json` DTO' wording was vacuous. `visuals.md`/`layout.md`
   amended in the same change. **Retest obligation, added to Milestone 6
   (final spec sync):** once Invariant 4 lands, re-verify this fix still
   holds under the reconnect-handshake regime — the basis-kind distinction
   this fix introduces must survive Invariant 4's rewrite of how/when
   `FirstObservedOpen` sessions arise.
5. **Invariant 4b (Claude reactive liveness).** `kill(pid, 0)` liveness,
   gated on Reconciliation's `$PPID` finding. Same two-step-deletion
   discipline and no-review-skip constraint as 4a.

   **Contingency resolved, 2026-09-19 (T03):** live test confirms `$PPID`
   resolves directly to the Claude Code process itself — no shell/tmux
   intermediary. The fork point does not materialize; this milestone
   proceeds as designed (`kill(pid, 0)` against the hook's `$PPID`). One
   narrow caveat carried forward, not a blocker: this holds for hook
   commands written as a single simple command (true of every hook
   definition in this codebase today) — a shell-pipeline hook command
   would force a persistent forked shell and wasn't tested. See
   `evidence/T03-ppid-live-test.md`.
6. **Final spec sync.** Remaining `client.md`/`overview.md`/`claude.md`
   amendments for Invariants 2-4b; retest of the standalone `FirstObservedOpen`
   display fix under the landed Invariant 4 regime (see above); milestone
   review of the whole run.

## Decomposition (Milestone 2)

| task | dependencies | notes |
|------|--------------|-------|
| T05 | none | pipeline of one, both harnesses in one task per advisor ruling |

## Roles (this run's config)

Bindings for the 2026-09-21 session (Ajeesh's choice): implementer
`deepseek-flash`, reviewer `luna`, advisor `sol`, bookkeeper `luna`. Earlier
sessions used `coder`/`coder-t##` implementers and a `deepseek-flash`
bookkeeper; the roles are unchanged, only the agent type differs per session.

- **advisor** — persistent `advisor` agent, respawned each session from
  `advisor-brief.md` + `delivery-profile.md` + `decisions.md` + `deferred.md` +
  the session handoff. Seat is `sol` by Ajeesh's standing choice: wait for its
  provider limit rather than substituting a weaker model; if a gate needs it
  before it recovers, pause and say so.
- **implementer** — one spawned per reviewed task; reads `refine-loop` itself and
  conducts the loop. In this harness subagents cannot spawn subagents, so the
  **conductor spawns the task's reviewer** and hands its agent id to the
  implementer, which still drives the loop and owns the fixes — separation is
  preserved (independent reviewer agent), only the spawn call moved.
- **reviewer** — spawned by the conductor per task on `luna`.
- **bookkeeper** — persistent `bookkeeper` agent on `luna` (a clerk-class `sonic`
  spawn failed at the provider with HTTP 400 in an earlier session before
  writing anything), seeded from `references/bookkeeper.md` + this run's dir +
  the state-file path.

## Git policy

`operates in: source`. Run branch `feat/invariant-rebuild-completion`,
created on entering Decomposition — never `main` (Invariant 1's landed
commits predate this run and its policy; not retroactive). Default commit
policy: implementer commits at loop-pass (contract's owns list + gate
report); bare tasks and milestone artifacts committed by the bookkeeper from
explicit paths, verified by the conductor at the bookkeeping step.

## Verification posture (advisor ruling, 2026-09-19)

The only real test environment is Ajeesh's live setup; he has restricted
running processes against it for the remainder of this investigation.
Invariant 4 (both halves) uses two-step deletion rather than direct removal
specifically because of this asymmetry — see Milestones 4/5. Rollback
triggers, recorded here per the advisor's ruling (not a proposal — binding
for this run):

1. **During the observation window** (checker running alongside live sweep):
   any divergence in the *under-reporting* direction (reactive path says
   Idle/absent, sweep finds Running) blocks deletion outright and reopens
   the milestone. Over-reporting divergence is a finding to investigate, not
   a blocker.
2. **After deletion — two triggers, distinguished by cause (advisor ruling, 2026-09-22,
   after T21 amended the state-truth policy).** One instance is enough for either; record the
   cause, never a frequency threshold.
   - **T14 transport/deletion trigger:** if authoritative reactive evidence says an OpenCode
     session is running or attention-bearing, yet it shows `Idle` or vanishes because
     cold-start/reconnect/SSE maintenance failed after the sweep deletion, revert T14 before any
     forward repair.
   - **T21 posture trigger:** if a genuinely active or attention-bearing session is hidden
     specifically because its evidence is stale and unattested at `W`, revert T21's demotion for
     that class and restore visible `Unknown`. Do not blame T14 unless investigation also shows
     reactive evidence was lost.
   The old single sentence ("any single instance of a session showing Idle or vanishing while
   genuinely running reverts the deletion commit") is superseded because it would treat T21's
   explicitly accepted risk as automatic evidence that T14 failed.
3. **Invariant 4b specifically**: `kill(pid, 0)` returning success for a
   recycled PID (dead Claude process, PID reused) is a named falsification
   case for its fixture tests, directly fed by Reconciliation's `$PPID`
   finding — if `$PPID` resolves to a shell/tmux intermediary that outlives
   Claude, this isn't an edge case, it's the normal path.

## Next action

Milestones 4a and 4b are both parked on **one** observation window, and both
step-two deletion contracts are sealed and undispatched:

- **T14** (`contracts/T14-sweep-deletion.md`, opencode 4a step two) — permission:
  zero `UNDER-REPORT`, at least some successful comparisons, no `UNRESOLVED`
  persisting for one session past T13b's retry cadence.
- **T17 v5** (`contracts/T17-claude-lease-removal.md`, Claude 4b step two) —
  permission: adequate comparable coverage with zero
  `PID_DEAD_WHILE_ATTENTION_BEARING` and zero
  `RECYCLED_PID_WHILE_ATTENTION_BEARING`.

The window is allocated to Ajeesh by this run's record ("Ajeesh, for a window he
chooses") and, per the advisor's 2026-09-21 ruling, a conductor-run capture is
**supporting evidence only** unless Ajeesh explicitly authorizes it; that
authorization is being requested. T17 additionally needs a live Claude Code
session with the dashboard hooks firing — a window with zero comparable Claude
sessions permits nothing, and synthetic fixtures are not a substitute.

When the window permits: dispatch T14, then T17 v5, then the Milestone 4a and 4b
reviews, then Milestone 6 (which must call out the deferred `Failed`-tool wait
item, retest the `FirstObservedOpen` display fix under the landed Invariant 4
regime, and complete the spec audit). Everything else in 4a/4b is gated: T10-T13,
T13a/b/c, T18, T19 (T19 v4 at `f8fd0ae`, re-measured live: 0 running of 500, 16
visible `unknown`, 0 of 7 parent/child edges with a running side), T15, T16.

Also open, not blocking either deletion: the visible-Unknown question (16 stale
historical sessions now render as 9 `unknown` tiles) is being put to Ajeesh.

## Run log

| date | event | stage | milestone | session |
|------|-------|-------|-----------|---------|
| 2026-09-19 | run created (container only, per user instruction to wait) | scoping | — | this session |
| 2026-09-19 | scoping loop with advisor: milestones, roles, git policy, verification posture and rollback triggers settled | scoping | — | this session |
| 2026-09-19 | advisor scoping gate: approved-to-begin with 2 fixes required (Epoch falsification seam named in Milestone 0; `FirstObservedOpen` display fix restored as named host task with binding acceptance criterion) — both applied | scoping | — | this session |
| 2026-09-19 | Ajeesh: pull `FirstObservedOpen` display fix out of this run, ship standalone first, redesign + retest after (advisor reversed its fold-in recommendation first) | scoping | — | this session |
| 2026-09-19 | Standalone display fix implemented and verified: `AttentionState::Running`/`Stale` carry `turn_start_is_exact`; `mosaic::view`/`block.rs` withhold the age string when false; `visuals.md` R6.7/R6.9 and `layout.md` amended; 4 new tests (766 total, all passing); build/clippy/fmt clean workspace-wide. Not yet committed — awaiting Ajeesh. Milestone 6's retest obligation stands unchanged. | scoping | — | this session |
| 2026-09-19 | Merged feat/invariant-rebuild-completion to main (c5e5a74): standalone FirstObservedOpen fix + Milestone 0 record (T01-T03 gates, advisor-brief, delivery-profile, contracts) | decomposition | 0 | this session |
| 2026-09-19 | Milestone 1 decomposed: T04-invariant1-spec-sync.md written, gate bare, no dependencies. Dispatched to clerk. | decomposition | 1 | this session |
| 2026-09-19 | T04 gated PASS (client.md R4, overview.md R3.4 corrected; claude.md R17 and client.md R1.7 confirmed no change needed). Milestone 1 complete. | execution | 1 | this session |
| 2026-09-19 | Ajeesh approved starting Milestone 2. T05-monotonic-epoch.md sealed (advisor Review Frame attached), gate refine-loop. Dispatched to coder implementer. | decomposition | 2 | this session |
| 2026-09-19 | Milestone 2 (Monotonic Epoch) signed off by advisor — T05 gate PASS (f6fa8d6), integration seam verified, no deferrals, one calibration finding recorded. | milestone | 2 | this session |
| 2026-09-19 | M4a scoping gap found: run_reconcile_sweep has 3 roles (staleness, admission, permission-reconcile), plan only accounts for role 1. T06/T07 dispatched to determine if roles 2/3 are subsumed by the reconnect handshake before drafting M4a's real contract. | decomposition | 4a | this session |
| 2026-09-19 | T06 and T07 both gated PASS: neither new-route admission nor permission-lane reconciliation is subsumed by the M4a reconnect handshake as designed. Both are genuine independent roles of the current sweep. Scope decision going to Ajeesh. | decomposition | 4a | this session |
| 2026-09-19 | Ajeesh proposed M4a design: reconnect triggers full REST resync (same as cold start), state replaced wholesale. Advisor: sound, stronger than PLAN.md's design, requires serialized reconnect (REST completes before new SSE subscribes) to stay race-free; existing fencing/watermark logic becomes removable dead code under this design. Two remaining unknowns before drafting M4a's contract: does list_sessions() include already-finished sessions (T08), and can a permission event actually be dropped on a healthy SSE connection (T09, same shape as the M3 subsumption question). Both dispatched to coder, gate bare, parallel. | decomposition | 4a | this session |
| 2026-09-19 | T08 gated PASS. All four M4a pre-decomposition investigations (T06-T09) now complete. T08 surfaced a likely-live production defect (is_running() always evaluates true on the actual running server version, beta-17823) — escalating to Ajeesh directly before drafting M4a's contract. | decomposition | 4a | this session |
| 2026-09-19 | T10 (is_running live defect fix) sealed and dispatched to coder, gate refine-loop. T11 (reconnect resync)/T12 (permission backstop) drafting next, blocked on T10's gate per advisor's condition. | decomposition | 4a | this session |
| 2026-09-19 | T10 gated PASS (1d179d9) — live is_running() defect fixed: both copies now read a cheap message-probe instead of the unreliable outcome/time.idle fields. T11/T12 unblocked. | execution | 4a | this session |
| 2026-09-19 | T11 (reconnect-resync mechanism) and T12 (permission backstop) sealed with advisor Review Frames. T11 dispatched to coder. T12 queued pending T11's gate. | decomposition | 4a | this session |
| 2026-09-19 | T11 contract amended v1→v2 mid-implementation: epoch-reset requirement was wrong (would break all future events for a resynced session), corrected to epoch-preserve for already-tracked sessions. Caught by implementer, corrected by advisor, before any code was written against it. | execution | 4a | this session |
| 2026-09-19 | resumed from session handoff: advisor+bookkeeper respawned, T11 predecessor's ungated WIP retained in tree as untrusted input (snapshot evidence/T11-wip-unreviewed.diff), stale Review Frame (v1 'epoch reset' wording vs contract v2's preserve requirement) returned to the advisor for refresh before T11 dispatch | execution | 4a | this session |
| 2026-09-19 | harness constraint discovered at dispatch: subagents in this session cannot spawn subagents, so the conductor spawns each reviewed task's reviewer and hands its agent id to the implementer, which still conducts the refine-loop itself via hub messaging — separation preserved (independent reviewer agent, implementer owns fixes), only the spawn call moved to the conductor | execution | 4a | this session |
| 2026-09-19 | escalation T11 open: credible Review Frame challenge from the refine-loop — reconnect resync versus the still-active reconcile sweep as a third mutating REST writer; escalated with no commit, no residuals above the line, no contested classification; brief at tasks/2026-09-19-invariant-rebuild-completion/escalation-T11.md; awaiting the advisor's disposition | escalation | 4a | this session |
| 2026-09-19 | T11 escalation opened and closed: refine-loop pass 1 exposed an incomplete serialization model (the still-running sweep is a third mutating REST writer and could overwrite newer resync state); implementer fixed it (independent response generation + falsifying regression test) and stopped without commit per the frame-challenge rule; advisor disposed contract-ambiguous — fix accepted correct-now, T11 commits after workspace criterion 7, T12's frame to be re-issued with a mutating-writer inventory, deferred fetch-failure trigger moved to before T13 | escalation | 4a | this session |
| 2026-09-19 | T11 gated PASS (d3feb84) — reconnect resync landed: REST resync serialized before SSE resubscription, epoch preserved for already-tracked sessions, fencing removed by named owner, spec R1.7/R4 synced; the conductor ran criterion 7 workspace-wide: 778 dashboard unit tests and every integration target green, clippy -D warnings clean, fmt --check clean | execution | 4a | this session |
| 2026-09-19 | Milestone 6 carried finding updated: the two previously-reported failures in crates/dashboard/tests/json_stream_state_change.rs did not reproduce — that target ran 2 passed / 0 failed (11.56s, the slowest target). Observed fact only; cause unknown. Milestone 6's retest obligation stands and should treat it as a possible environment-dependent flake rather than a known-red test | execution | 4a | this session |
| 2026-09-19 | T13a sealed (bare, read-only): adjudicates whether a persistent per-session message-fetch failure can suppress all sessions' liveness after the sweep is demoted — the advisor's pre-T13 blocking condition; dispatched in parallel with T12 (read-only, no write-surface overlap) | decomposition | 4a | this session |
| 2026-09-19 | T13a gated PASS (bare): persistent per-session message-fetch failure is undetermined by documentation — nothing permits or excludes it — and the landed reconnect resync withholds the global SSE subscription for all sessions when any one session's fetch errors, so the advisor's pre-T13 condition resolves to a fix rather than an accepted assumption; T13b (selective failure isolation) drafted, dispatched after T12 gates, T13 blocked behind it | execution | 4a | this session |
| 2026-09-19 | T13c withheld by the advisor as a PROFILE CHALLENGE: preserving prior state on an unavailable observation trades false Running for possible false Idle (lost attention), and the approved profile makes both bars non-deferrable — no sealing until Ajeesh picks preserve-prior-state / observable unknown-degraded state / keep conservative assume-running. Brief: escalation-T13c.md. T13c blocked; T13 stays blocked behind T13b+T13c; T12 unaffected and in flight | escalation | 4a | this session |
| 2026-09-19 | T13c escalation closed — Ajeesh approved option (b), an observable degraded/unknown per-session state for an unavailable observation (false Running and false Idle both rejected as posture); T13c re-cut to own the state model, render path, --json DTO and specs; advisor frame requested for the revised contract; T13 stays blocked behind T13b and the revised T13c | escalation | 4a | this session |
| 2026-09-19 | Provider failure: the `sol` model (openai-codex/gpt-5.6-sol) hit its usage limit, killing the T12 implementer mid-loop after it had fixed the pass-1 finding and was rechecking formatting (12m29s). Its work is preserved uncommitted in `crates/dashboard/src/opencode/{mod,mod_tests,mapper,mapper_permission,mapper_tests}.rs`, snapshot at evidence/T12-wip-unreviewed.diff; the reviewer is alive and idle with full context, and T12 resumes with a replacement implementer on a different model | execution | 4a | this session |
| 2026-09-19 | Provider failure: the persistent advisor (`sol`) also hit the same usage limit and cannot be woken for new judgment until it resets or its model is changed by Ajeesh. Advisor output already in hand and sealed: T13b and T13c Review Frames, the T13c boundary corrections, and the delivery-profile amendment text | execution | 4a | this session |
| 2026-09-19 | Ajeesh chose to keep the advisor on `sol` and wait for its provider usage limit to reset rather than switch models; advisor-dependent gates (milestone reviews, escalations) pause until it recovers, and T12's completion does not need it | execution | 4a | this session |
| 2026-09-19 | T12 gated PASS (713fecb) — permission-lane reconciliation extracted into its own independent 60s loop with a five-writer CONTRACT inventory and ordering regressions; criterion 7 verified (936 passed / 0 failed, clippy -D warnings clean, fmt clean); the loop was finished by a replacement implementer after the sol provider failure, committed diff byte-identical to the failure snapshot | execution | 4a | this session |
| 2026-09-19 | T13b gated PASS (cf09ae2) — selective reconnect-resync failure isolation: a per-session message-fetch failure no longer withholds the global SSE subscription, healthy listed sessions commit, tracked failures keep their prior snapshot, unobservable new sessions are not admitted, and a global list failure still retries the whole resync; the isolated retry lane reuses the existing detail fence and response watermark; criterion 8 clean (make build/test/clippy/fmt exit 0) | execution | 4a | this session |
| 2026-09-19 | T13c boundary re-cut (contract v1→v2, conductor): implementer and reviewer independently reproduced pre-coding that `MessageFetch::NotRequested` conflates known-running with genuinely-unavailable and that the distinguishing fact is produced inside `run_reconcile_sweep`, a seam v1 assigned to T13/T14; v2 adds the producers' observation-outcome plumbing, required behavior 9 (producer distinction) and a counter-falsification criterion, with the advisor's frame unchanged — recorded for confirmation at the milestone review | execution | 4a | this session |
| 2026-09-19 | T13c pass-1 review found a P1 release-bar defect (Unknown cards would render a fabricated `0s`) plus three gaps; the implementer stopped instead of fixing, and the conductor sent it back with dispositions — withhold instead of render, clear on tool events, amend the JSON requirements and bump `schema_version` to 2 under their own R15, add the permission-event negative test; work preserved at evidence/T13c-wip-unreviewed.diff | execution | 4a | this session |
| 2026-09-19 | T13c gated PASS (04b0e6e) — an unavailable observation now displays as an explicit unknown per-session state in the model, the session card and `--json` (schema_version 2), with producers distinguishing known-running from unavailable, clearing only on evidence that establishes the truth, and the fabricated `0s` withheld rather than rendered; criterion 9 clean (790 dashboard tests, clippy/fmt clean) | execution | 4a | this session |
| 2026-09-19 | T13 sealed v1 and dispatched to coder-t13 — the advisor's frame plus three correctness additions: an atomic comparison window (read an existing reactive generation before and after the REST observation; changed ⇒ `SUPERSEDED` with no directional line), five distinct classes (`UNDER-REPORT`/`OVER-REPORT`/`INCOMPARABLE`/`SUPERSEDED`/`UNRESOLVED`), coverage accounting so "zero under-reports across N successful comparisons" is distinguishable from "nothing comparable", a no-write proof covering health/routes/permissions/fences, and a T14 permission condition (zero `UNDER-REPORT`, some successful comparisons, no `UNRESOLVED` past T13b's retry cadence). The advisor also confirmed the T13c v2 boundary re-cut as correct-now | execution | 4a | this session |
| 2026-09-19 | T13 escalation open: pass-1 review confirmed the divergence instrument sound but found the demotion removed the adapter's only cold-start enumeration-and-admission path (a session already waiting before the TUI connects would never appear), whose fix lies outside the contract's boundary; a secondary question is whether health's `SweepOnly`/`SseReconnecting` states should survive the checker being unable to write health. Brief: escalation-T13.md; implementer parked, nothing committed | escalation | 4a | this session |
| 2026-09-19 | T13 escalation closed — advisor ruled contract-boundary-incomplete, correct-now in v2: the initial-connect branch runs the existing serialized resync (restoring cold-start admission the sweep's first pass implicitly owned), and health keeps `SseReconnecting` from the reconnect flag alone while `SweepOnly` and its freshness plumbing are removed; implementer resumed against v2 | escalation | 4a | this session |
| 2026-09-19 | T13 pass-2 escalation open: the divergence checker's first comparison can precede the initial resync's baseline, so launch could emit false `UNDER-REPORT` lines — the class that blocks T14 — and the implementer stopped under the pass-2 rule with no commit; uncontested fixes (clippy/criterion 9, stdout-exclusivity test, stale prose) proceed in parallel. Brief: escalation-T13-pass2.md | escalation | 4a | this session |
| 2026-09-19 | T13 pass-2 escalation closed — advisor ruled correct-now, in scope, shape 1: the checker does not begin comparing until the initial resync reaches the baseline-established point that releases the first SSE subscription (global list failure keeps both waiting; selective failure releases both on the partial baseline), with pre-baseline never encoded as SUPERSEDED and `sse_ready` not reused as the gate; verified by a targeted pass, frame unchanged | escalation | 4a | this session |
| 2026-09-19 | T13 gated PASS (8408434) — the 60-second sweep is now a non-mutating divergence checker (zero-write including health, atomic comparison window, five classes with `UNDER-REPORT`/`OVER-REPORT`/`INCOMPARABLE`/`SUPERSEDED`/`UNRESOLVED`, coverage accounting distinguishing "zero under-reports across N comparisons" from "nothing comparable", one injected stderr log seam), cold-start enumeration/admission restored through the existing serialized resync before the first SSE subscription, and health derived from transport fact with `SweepOnly` and its plumbing removed (schema_version 2→3); criterion 9 clean, 797 tests | execution | 4a | this session |
| 2026-09-19 | session end — resume point: Milestone 4a's T13 is gated (8408434) and the divergence checker is in place; T14 (delete the sweep) is blocked on Ajeesh's observation window, whose permission condition is zero UNDER-REPORT with at least some successful comparisons and no UNRESOLVED past T13b's retry cadence. The branch feat/invariant-rebuild-completion is unmerged by design (no merge until a milestone closes cleanly and Ajeesh asks). Nothing is in flight: no running agents, no uncommitted source work | execution | 4a | this session |
| 2026-09-19 | Milestone 4b groundwork opened while 4a is parked on Ajeesh's observation window: T15 sealed (bare, read-only) and dispatched to inventory-t15 — Claude-side liveness (the lease/heartbeat mechanism and its consumers, whether a pid reaches the adapter today, and the falsification plan for the recycled-PID case) ahead of Milestone 4b's contract. Read-only, disjoint from 4a's surface, so it cannot disturb the window | decomposition | 4b | this session |
| 2026-09-19 | T15 gated PASS (bare) — Claude-side liveness inventory: the lease is 10 minutes (not the design's 45), no pid crosses the hook boundary today, and `kill(pid,0)` alone is unsound against a recycled pid, so Milestone 4b's contract must add a `(pid, start-time)` identity at ingress with an explicit ambiguity policy before any deletion; consumer inventory and second-order risks recorded | decomposition | 4b | this session |
| 2026-09-19 | T16 sealed and dispatched to coder-t16 — Milestone 4b step one: hook-parent identity (os parent query plus birth-time sample, no user-facing config change), bounded wire fields with explicit `Unknown(reason)` distinct from invalid-envelope rejection, per-route tuple binding with no inheritance from the logical parent, and a non-mutating checker whose probe classes are `PID_ALIVE`/`PID_DEAD`/`RECYCLED_PID`/`INCOMPARABLE` with no `AGREE` and a probe × raw-lease cross-product; the lease and heartbeat stay authoritative and untouched. Both source design docs carry a dated erratum for the verified ten-minute lease | decomposition | 4b | this session |
| 2026-09-19 | Lease-value erratum placed in `tmp/state-tracking-invariants-design.md` (on disk only — the file is gitignored by the repo's scratch convention, so it is deliberately not force-added); the correction's durable homes are decisions.md, PLAN.md's Invariant 4b bullet, T15's evidence, and the committed erratum in tasks/2026-09-14-invariant-rebuild/design.md | decomposition | 4b | this session |
| 2026-09-19 | Network outage (DNS: `getaddrinfo ENOTFOUND chatgpt.com` / `api.deepseek.com`) killed the T16 implementer `coder-t16` after 23m and its reviewer `reviewer-t16` after 24m with no usable output, so no review pass completed; T16's work survived uncommitted in the tree (13 files, ~934 insertions) and is snapshotted at evidence/T16-wip-unreviewed.diff. Connectivity verified restored (api.deepseek.com → 401, chatgpt.com → 403). T16 restarted with a fresh pair — implementer `coder-t16b`, reviewer `reviewer-t16b` — which must audit the inherited work against contract v1 before building on it and take the first full review pass | execution | 4b | this session |
| 2026-09-19 | T16 escalation open: the cross-product marks only `PID_DEAD` × attention-bearing as blocking deletion, but `RECYCLED_PID` × attention-bearing is the same hazard (a recycled pid proves the captured process is dead) and is currently recorded-only — a gap in the contract the conductor authored, so the implementer holds that change and the advisor rules; the rest of the pass-1 findings are being fixed in parallel | escalation | 4b | this session |
| 2026-09-19 | T16 escalation closed — the advisor confirmed the deletion-blocking predicate as confirmed original-process death × attention-bearing lease, satisfied by `PID_DEAD` or `RECYCLED_PID`; `RECYCLED_PID_WHILE_ATTENTION_BEARING` is now its own named blocking finding rather than folded into the dead-pid one, a recycled pid over a non-attention-bearing lease stays recorded-only, and the window's permission condition requires zero findings of either class. Contract v2 sealed with a re-issued frame | escalation | 4b | this session |
| 2026-09-19 | T16 gated PASS (98150f1) — Claude process identity now crosses the hook boundary (os parent query plus a birth-time sample, no user-facing hook-config change) with bounded wire fields, per-route tuple binding, and a non-mutating PID checker whose classes are `PID_ALIVE`/`PID_DEAD`/`RECYCLED_PID`/`INCOMPARABLE`; the probe × lease cross-product names both process-death safety findings as blocking T17, the ten-minute lease and 30-second heartbeat remain authoritative and untouched, and criterion 10 is clean (805 tests). T17's obligations — death-versus-late-envelope ordering, exactly one terminal publication, and citing T15's verified ten-minute lease — are recorded in the adapter CONTRACT as blocking acceptance items | execution | 4b | this session |
| 2026-09-19 | T17 sealed v1 (Milestone 4b step two) — the probe lane becomes the authoritative reaper (alive probes publication-silent, `PID_DEAD`/`RECYCLED_PID` drive one `SessionGone`-class retirement, incomparable never retires), exact death/late-envelope semantics with per-incarnation tombstones and reincarnation, incomparable identity surfaced through T13c's per-session Unknown, already-open turns keep visibility without fabricated activity, and every lease/heartbeat component without a named current caller is deleted; dispatch remains gated on Ajeesh's observation window | decomposition | 4b | this session |
| 2026-09-19 | T14 drafted while the run waits on Ajeesh's window: delete the opencode sweep, the divergence checker, `RECONCILE_INTERVAL`, their logging/coverage, any fence or generation used solely by them, the one-shot `initial_resync_done` gate and the checker's tests, plus the residual periodic-sweep wording in `client.md`; the advisor is ruling on its gate mode and whether any of that wording belongs to Milestone 6 instead. Both step-two deletion contracts (T14 opencode, T17 Claude) are now drafted or sealed and each waits on the window | decomposition | 4a | this session |
| 2026-09-19 | T14 sealed v1 — the advisor ruled the deletion's gate report-only (the window proves the replacement, not the deletion diff), confirmed the scope split, and corrected the post-condition to "no periodic `list_sessions`/session-message reconciliation sweep, permission backstop the only remaining periodic REST lane" with transport timers out of scope. Both step-two deletions (T14 opencode, T17 Claude) are now sealed and wait only on Ajeesh's observation window | decomposition | 4a | this session |
| 2026-09-19 | session end — resume point: both deletions are sealed and equally gated on Ajeesh's one observation window, whose two permission conditions are recorded (T14: zero UNDER-REPORT, successful comparisons, no UNRESOLVED past the retry cadence; T17: adequate comparable coverage, zero findings of either blocking class). On the record: dispatch the permitted deletion(s), then the Milestone 4a and 4b reviews, then Milestone 6. Criterion gates were green at every landing (805 tests at the last full run); nothing is in flight | execution | 4a/4b | this session |
| 2026-09-19 | T18 finding recorded (brief: escalation-T18-falsified-recency.md): agentgrid renders old opencode sessions as active and needing attention. Ajeesh reported it; the conductor reproduced it live (`agentgrid --json` against his own opencode2 server) — the cold-start resync admits the unfiltered session list (500 sessions = the server cap, 29 projects; 349 older than 7 days, newest 8.1 hours) and its mapper emits a `SessionMetadataUpdated` alongside each observation, advancing the session's freshness to the receipt instant, so all 500 report `last_activity_age_secs: 1`, 484 classify `needs_you` (needs_kind `nudge`) and 129 rows render; that overwrite is also what stops the 15-minute window from demoting them to hidden `Idle`. The rules predate this run, but T13's cold start moved the publication from ~60s in (the old sweep fenced freshly-bound routes to its next pass) to t≈1s. Treated as a blocker on closing Milestone 4a — the flooding is on the path T14 keeps; T18 awaits the advisor's frame ruling and is not startable | execution | 4a | this session |
| 2026-09-19 | T18 sealed at contract v2 (Milestone 4a, blocking) — the advisor ruled the finding CORRECT NOW, then revised its own v1 scope from "(a) canonical freshness only, `inventory.counts` may keep `needs_you` as truthful invisible data" to "(a)+(b)": the JSON surface reporting 484 `needs_you` while the TUI renders 120 is itself a false state, so the existing active window must also govern JSON classification, visibility and counts. Two coupled causes: (a) the resync's `SessionMetadataUpdated` sibling carries no source timestamp, so `freshness_at()` falls back to the receipt instant and overwrites the truthful `source_updated_at` its sibling observation just set; (b) the JSON projection never applies `W`, contradicting JSON requirements R22/R41/R46/R47 and `overview.md` R3.4. Gate report-only; T18 gates before T14 and before Milestone 4a closes, and must not run concurrently with T14 or T17 | decomposition | 4a | this session |
| 2026-09-19 | T18 premise correction recorded (escalation-T18-premise-correction.md): at T18's in-flight review the reviewer falsified the conductor's *explanation* of the live measurement, not the measurement. The conductor had told the advisor the JSON surface never applies the window — making `inventory.counts` (484 `needs_you`) versus `layout.counts` (129) a self-contradiction — and the advisor's (b) mandate rested on that. File:line evidence shows the JSON path does run the one classifier (`json_stream/comparable.rs:127` `reclassify(sessions, now, window)`, inventory built from `reclassified` at `:129-132`, `from_observation(.., &snapshot.attention)` at `:196`, `visible = state != Idle` at `:212`, same window at `sink.rs:225`); it showed 500 visible / 0 idle only because defect (a) had already stamped every `last_updated` to now, leaving nothing to demote. The count gap is scope, not a second classifier: `inventory.counts` folds all discovered records including subagent children (`dto.rs::fold_counts`) while `layout.counts` is `compute_header_counts(&projects)`, which never touches `.subs` (`mosaic/mod.rs:273-300`) — 500 − 129 = 371 subagent children. Consequence: (a) is the sole root cause of the observed false state; what remains of (b) is the R47 agreement test plus spec explicitness, not a `json_stream` behaviour change. The framing error was the conductor's; T18's commit is held pending the advisor's revised ruling, with both agents told: no `json_stream` behaviour change, keep local work unstaged, hold the commit | execution | 4a | this session |
| 2026-09-19 | T18 re-cut to contract v3 — the advisor accepted the reviewer's correction as decisive and withdrew its coupled-failure premise, leaving one implementation defect: the sibling resync metadata event advancing session freshness from receipt time (the JSON surface's own window classifier was already correct). v3 changes: `json_stream/*` owns the R47 agreement test only (no behaviour change; `inventory.counts`, classification and the visibility rule untouched); the `transcript_state.rs` comment fix is an explicit documentation-only item; the JSON requirements amendment must state both dimensions (same post-window classification; distinct populations — inventory counts all discovered records including nested subagent children, layout counts the top-level tile population; "same aggregate semantics as the TUI" means same definitions, not identical totals; cross-reference R47); and the live proof asserts per record rather than per total, with no count-equality assertion. The v3 Review Frame replaces v2's; the commit hold is lifted and the implementer is cleared to commit on pass | decomposition | 4a | this session |
| 2026-09-19 | T18 review residual adjudicated **in scope and required, not a re-cut**: `SessionObservationUnavailable` is observation-derived yet its `freshness_at()` fell through to receipt time (`observation_kind`'s early return at `opencode/mapper.rs:2179-2181`, reachable from the reconnect resync at `mod.rs:895` and from a detail failure) — the same false-recency class, on a path reachable whenever one session's message fetch fails during a reconnect. v3 req 1 already says every canonical event derived from a single REST observation carries that observation's harness-reported activity time, so the fix must cover it. Two sub-cases, both owned code: (1) `info` present with the message fetch failed → the Unavailable event carries the response's own `info.time.updated`, with a test pinning it; (2) `info` itself failed → no trustworthy time exists, so v3 req 4 applies (tracked route: no freshness advance; untracked route: no admission). The gate report's provenance trace must enumerate every canonical kind per emission site with the freshness basis each takes, both sub-cases included, and the reviewer checks it that way. No new threshold, no new R-number, no second expiry mechanism | execution | 4a | this session |
| 2026-09-19 | Session end — T18 cancelled mid-flight at Ajeesh's instruction to hand off and stop: both T18 agents were cancelled, the work in progress is uncommitted and **ungated** (no `gates/T18-report.md`, no `evidence/T18-cold-start-proof.md`) and the cancelled loop landed **no commit**, so the snapshot is direction rather than reviewable work. WIP snapshotted at `evidence/T18-wip-unreviewed.diff` (12 files / 526 lines; `Makefile` deliberately excluded) and the session handoff rewritten at `tasks/2026-09-19-invariant-rebuild-completion.handoff.md` (supersedes the previous session's brief at the same path, still-valid cargo carried forward). Resume: T18 against contract v3, then the T14 and T17 deletions if Ajeesh's observation window permits, then the Milestone 4a and 4b reviews, then Milestone 6 | execution | 4a | this session |
| 2026-09-21 | Session resumed under a fresh conductor: advisor (sol) and bookkeeper respawned from advisor-brief.md + delivery-profile.md v1 + decisions.md + deferred.md; director's decision recorded — T18 is resumed as inherit-and-finish rather than discard-and-restart, a fresh implementer auditing evidence/T18-wip-unreviewed.diff against contract v3 before keeping any inherited line | execution | 4a/4b | this session |
| 2026-09-21 | T18 resume protocol adjudicated — advisor (sol) ruled APPROVED TO INHERIT AND FINISH, WITH A RESET GATE: the cancelled loop's snapshot (evidence/T18-wip-unreviewed.diff, 12 files / 526 lines, Makefile excluded) is an untrusted implementation proposal with zero gate, evidence and review credit, kept only hunk by hunk where a v3 requirement or necessary mechanical migration justifies it; the fresh refine-loop starts at pass 1 and the fresh reviewer reviews the complete final candidate against contract v3; conditions and the extra gate evidence (Inherited WIP audit ledger, the ~46-line json_stream/change_detect.rs disposition, a direct Claude mapper-level producer test, both SessionObservationUnavailable sub-cases, provenance matrix, fresh-pass reviewer statement) are recorded in the contract's 2026-09-21 addendum. Roster for this session recorded as Ajeesh named it: implementer deepseek-flash, reviewer luna, advisor sol, bookkeeper luna | execution | 4a/4b | this session |
| 2026-09-21 | T18 gated PASS (4976731) — REST observation freshness is the harness's own activity time, never receipt time; the reset-gated inherit-and-finish loop passed both review passes with all v3/addendum evidence and the live cold-start proof; no residuals, challenges or new deferrals. Next: T14/T17 observation window on the committed T18 build | execution | 4a/4b | this session |
| 2026-09-21 | Session end — T18 gated PASS at 4976731 (report-only refine loop, 2 of 2 passes, no residuals/challenges/contests; the cancelled loop's snapshot was inherited as untrusted direction with a reset gate and every hunk re-derived from v3) and record-committed at 14163ee; the M6 pre-existing json_stream_state_change obligation was diagnosed read-only at e3254ef (both tests pass at HEAD; the archived failure was a SIGINT-timing race in the --json shutdown loop, now pinned once; no overlap with T14/T17/T18); a 2026-09-21 window sample was captured and recorded as supporting evidence only, because the binary behind it was built from the tree carrying T18's uncommitted WIP — the authorised window must be run on the T18 build. Nothing is in flight; both remaining tasks are blocked on Ajeesh's window | execution | 4a/4b | this session |
| 2026-09-21 | Decomposition corrected while the run waited on Ajeesh's window — the conductor found the 30-second synthetic heartbeat lane has a live OpenCode caller (opencode/mod.rs:460, loop at :1340, listed in the module doc at :426-430), so T17 as written could have retained the shared scheduler and closed the run with Invariant 4 unclosed; the advisor ruled it an unowned residual (not a T14-style transport-timer carve-out, and not deferrable to Milestone 6). T19 ('Remove OpenCode's synthetic heartbeat; open-turn visibility from authoritative facts', Milestone 4a, blocking) drafted and awaiting the advisor's Review Frame; T17 recut v1→v2 (T19 a precondition, the retention escape replaced by escalation, the inventory required to conclude no remaining runtime caller). Ordering recorded: T19 needs no observation window, so it dispatches first, then the window is gathered on the post-T19 build, then T14, then T17 — T14's window evidence must not be measured against machinery the run is removing. Root cause of the miss: T15's lease-caller inventory was generalized to heartbeat-scheduler ownership | decomposition | 4a/4b | this session |
| 2026-09-21 | T19 sealed v1 and ready to dispatch — the advisor withheld the first draft's Review Frame because it left a mechanism/boundary conflict to implementation taste (a rule keeping an open turn visible past W could bypass Claude's still-authoritative lease; session_state was read-only; the classifier is shared by both projections). A read-only inventory (evidence/T19-mechanism-inventory.md) resolved it from code rather than taste: the lease is already carried in the snapshot as a mandatory field of AttentionState::Running/Stale's private LivenessBasis (snapshot.rs:129-131, :277), whose existing public-in-crate judgment LivenessBasis::category(now) already returns Running for any age on an untimed basis (snapshot.rs:310-331, :311-312) — so the policy needs no new session_state surface, only that shell/reclassify.rs's W arm stop demoting on age alone when attention is Running and that same liveness category is still Running. The advisor ruled the policy stays in the W arm (moving it into category/snapshot.rs would conflate two judgments and disturb T17's ownership), that session_state/snapshot.rs is read-only as a settled boundary, and that the rule is provably unreachable for lease-governed Claude before T17 because the lease (10 min) is shorter than W (15 min). Findings recorded: OpenCode SSE health is process-global, never per-session, so transport health cannot be the sustaining fact (the resync's per-session observation outcomes are); overview.md R3.4 currently states the opposite rule and must be amended; both adapters are live heartbeat callers. Acceptance 1 corrected on the advisor's instruction: ownership removal is proven by the current-caller inventory and no-synthetic-publication by a deterministic/fake-clock behaviour test, not by source-text pinning or a wall-clock wait | decomposition | 4a | this session |
| 2026-09-21 | T19 escalation opened — pass 1 of the refine loop stopped on a real finding: the implementer's independent probe showed `machine.attention()` masks an open turn/tool as `NeedsYou` whenever an active human wait exists, and `AttentionState::NeedsYou` carries no liveness basis into `SessionSnapshot`, so the sealed W-arm exemption (Running-with-current-liveness only) cannot see a permission wait backed by an open turn; with the 30-second republish gone, an unmet permission wait ages out to Idle/hidden at W = 15 min. The reviewer and the advisor both agree: non-deferrable, a blanket NeedsYou exemption is unacceptable because it would keep historical closed verdicts current, and the session_state read-only boundary is falsified if the snapshot masks the needed fact. No third pass, no commit; brief at escalation-T19.md; a read-only inventory of the NeedsYou representation, its clearing events, both projections and the Claude-side shape was commissioned to give the ruling its facts | escalation | 4a | this session |
| 2026-09-21 | T19 escalation closed — advisor ruled contract/decomposition incomplete, correct now. The implementer's deterministic probe (real SessionMachine, untimed OpenCode admission, permission-requiring open tool plus HumanAttentionRequested, reclassify at 20 min) showed attention NeedsYou with heartbeat_eligible true yet the v1 rule demoting it to Idle: the removed lane covered wait-bearing open turns because heartbeat_eligible never inspects the human wait, and NeedsYou carried no liveness. Advisor adopted option 1 — carry the existing LivenessBasis on AttentionState::NeedsYou, populated in both producers and read by the shared W classifier — and named the root cause a modelling gap (AttentionState collapsed presentation precedence and liveness). T19 v2 sealed with the general invariant (every attention that can be age-demoted while masking an open turn must retain the adapter-asserted liveness basis), explicit migration of every constructor, the four new proofs, unchanged JSON wire shape, and a reissued frame; its review is a fresh full pass (the stopped pass earned only the reproduction). T17 amended v2→v3: behavior 5 covers every attention backed by an open turn/tool including an active-human-wait NeedsYou, consumes T19's shared surface, frame reissued, attention-bearing waits named load-bearing. A correlated tool finishing Failed is recorded in deferred.md for Milestone 6 rather than fixed here. Records committed with the seal | escalation | 4a/4b | this session |
| 2026-09-21 | Session end — T19 gated PASS at 9feda68 (report-only refine loop, 2 passes, fresh full pass over the v2 candidate): OpenCode's 30-second synthetic publication lane is removed with zero OpenCode heartbeat callers remaining, `AttentionState::NeedsYou` now carries the existing `LivenessBasis` through both producers with every constructor migrated explicitly, and the shared `W` arm defers age-demotion only for attention whose basis still categorizes it live — so a live permission wait stays visible while a closed verdict and an expired lease still demote; JSON wire shape unchanged; overview.md R3/R3.4 and client.md R1.3/R1.7/R4.1 synced; record committed at 96cb31c. The run is now blocked only on Ajeesh's observation window, which must be gathered on this T19 build; then T14, then T17 v3, then the Milestone 4a and 4b reviews, then Milestone 6 where the deferred Failed-tool wait must be called out. Nothing in flight | execution | 4a/4b | this session |
| 2026-09-21 | T17 recut v3→v4 on Ajeesh's question whether removing Claude's heartbeat is safe given its sparse events. Reading the code to answer established that the heartbeat never covered the case he named — heartbeat_eligible is lease-bounded, so a Claude turn silent for more than ten minutes was already demoted while its process was alive — and that v3 never said what Claude's liveness basis becomes after the lease is deleted. The advisor ruled the plain-untimed reading insufficient and material: PID liveness is process evidence, not turn-terminal evidence, so admitting Claude untimed would trade a bounded false negative for an unbounded false positive (a lost Stop is unobservable on a push-only transport, the lease's own documented purpose). v4 therefore replaces the lease's truthfulness function: the lease and every heartbeat component are deleted, a matching-live identity preserves visibility, an ordinary open turn with no new hook evidence past W becomes the existing visible Unknown rather than Idle or indefinitely Running, a new authoritative hook clears it, dead/recycled retires once, incomparable is Unknown immediately, and an active human wait stays NeedsYou/visible past W while the identity matches while a closed-verdict NeedsYou ages out. The Claude/OpenCode difference must be modelled harness-neutrally as a liveness-authority distinction (SSE transport has loss detection and reconnect-authoritative resync; push-only hooks do not), T17 owning that shared surface with an escalation clause. Seven deterministic directions required on both projections; transcript-derived terminal evidence explicitly kept out; frame reissued. Still sealed and undispatched, so the recut costs nothing | decomposition | 4b | this session |
| 2026-09-21 | T19 post-landing escalation opened — Ajeesh reported old opencode sessions shown as running; measured live on the T19 build: 500 sessions, 16 `running` and visible (ages 1.7-12.7 days, empty current_action), 9 rendered rows, against T18's proof of 500/500 Idle and zero rows on the same server. Cause traced read-only: `is_running` defaults true for a NotRequested/Failed probe (mapper.rs:2296-2301) and `latest_message_finished` is false when the newest message is a user message or unfinished, so an inconclusive probe asserts OpenNow, the machine opens Phase::Running{FirstObservedOpen} that no path re-evaluates, OpenCode's untimed admission never expires it, and T19's amended W arm exempts it — the pre-T19 unconditional demotion was the only thing hiding it, and the removed heartbeat never covered this class at all (a FirstObservedOpen turn with no open tool is not heartbeat-eligible). T19's binding rollback trigger explicitly blocks the commit in this case, so the advisor adjudicates between a mapper default-unknown fix, a classifier current-attestation rule (the visible-Unknown shape T17 v4 adopted for Claude), or both; T14 and T17 must be checked against the resulting rule | escalation | 4a | this session |
| 2026-09-21 | T19 post-landing escalation closed — advisor ruled the 'old sessions shown running' report a core model/source-truth gap, corrected now as a fix-forward T19 v3 (no revert of 9feda68). Two distinct responsibilities: source truth (an inconclusive REST probe must never assert OpenNow — only a wire-identified unfinished assistant message may attest observed-open; user/absent/NotRequested/failed yield Unknown at any age, so a fresh unanswered-user session is Unknown, not Running) and expiry (the shared model carries the open assertion's provenance/authority harness-neutrally; a REST FirstObservedOpen is current only while its evidence is inside W and becomes visible Unknown past W; an event-attested turn on a loss-detecting authority stays Running beyond W; Claude's push-only authority is loss-blind, so even an event-started turn with a live pid becomes visible Unknown after W). Either rule alone leaves one false-state direction open. T19 v3 owns the typed REST probe/gates, observation mapping, the provenance fact in the shared basis, the W classifier, both projections' tests and the affected specs, and requires a fresh full refine-loop plus a post-fix live --json proof on the same server asserting per record that the historical records are not current Running. T14 gained a T19-v3 precondition (it must show v3's regressions unchanged and must not redesign the classifier) and T17 was recut to v5 (consume the shared authority model; loss-blind Claude becomes Unknown past W even event-started). Both stay undispatched until T19 v3 gates; Milestone 4a cannot close until then | escalation | 4a | this session |
| 2026-09-21 | T19 amended v3→v4 (Rule 3, attestation-aware rollup) on runtime evidence obtained by instrumenting two throwaway worktrees pre- and post-T19 and running them read-only against Ajeesh's server: pre-T19 500 idle/0 visible/0 rows versus post-T19 16 running/all visible; 22 NotRequested→is_running=true observations in 1000 (Rule 1's door) explain 11 of the 16, and the remaining 5 are their parents, promoted to Running by reclassify's R6 stage from a child's live basis after their own ClosedNow observations had been applied and published as NeedsYou (epoch guard proven innocent: 0 StaleTurnEpoch drops; keys stable). The advisor ruled the rollup a third consumer of attestation rather than a separate defect, added Rule 3 (promotion consumes post-attestation effective classification; monotonic-evidence invariant), restated Rule 1 (no boolean collapse; NotRequested is fetch-control, not liveness), and extended the frame, boundaries, behaviours and acceptance (five rollup directions plus a per-record-and-per-relationship live proof). T14's precondition now requires the attestation-aware rollup to be preserved unchanged; T17 consumes it for Claude subagent hierarchies with no second promotion rule. Handed to coder-t19 mid-flight; its reviewer must pass against v4 | execution | 4a/4b | this session |
| 2026-09-21 | T19 gated PASS at f8fd0ae (v4) — the fix-forward completes the source-truth repair: typed wire evidence replacing the boolean collapse, attestation-bounded open assertions, and an attestation-aware rollup whose invariant is that aggregation may preserve or weaken a child's certainty but never strengthen Unknown into Running. The conductor re-measured with the same instrument that found the defect: a worktree at f8fd0ae run read-only against Ajeesh's server showed running 0 across the full 500 (16 unknown), 0 running rows in the layout model, and 0 of 7 parent/child edges with a running side, at every step of the 13-record ramp — independently confirming the gate report. Disclosures recorded by the implementer: the divergence checker's probe helper was renamed because it referenced the deleted client function (it decides no turn; T14 deletes it), and the Rule 2 expiry runs in the windowed arm only because Window::All carries no numeric bound. T14 and T17 remain sealed and blocked on Ajeesh's window | execution | 4a/4b | this session |
| 2026-09-21 | Session end — handoff written and the branch left at f8fd0ae (T19 gated at v4, independently verified against the live server: 0 running of 500, 16 visible unknown, 0 of 7 layout edges with a running side). Carried forward in the brief: the debugging chain that produced T19 v3/v4 and the instrumented-worktree method that verified it; the note that the divergence window cannot falsify classification bugs because both sides share the mapper (so T14's window evidence is its zero-write and permission conditions only); the spawn-policy fix in the user-level agent definitions; the unresolved UX question of nine visible unknown tiles where the old build hid those rows; the oh-my-pi workstream's branch recommendation; and the Milestone 6 obligations (deferred Failed-tool wait, FirstObservedOpen retest, and the json_stream_state_change failures diagnosed as a non-reproducing SIGINT shutdown race). T14 and T17 v5 stay sealed and blocked on the observation window | execution | 4a/4b | this session |
| 2026-09-21 | session start — bindings verified; resumed execution at Milestone 4a/4b as “this session” | execution | 4a/4b | this session |
| 2026-09-21 | Ajeesh directed committing the pending working tree and merging to main; tree committed at 2652a8e (Makefile e2e target, dev/ scripts, prior run records) and main fast-forwarded c5e5a74 → 2652a8e (91 commits); the run continues on feat/invariant-rebuild-completion | execution | 4a/4b | this session |
| 2026-09-21 | Session resumed under a fresh conductor; advisor (sol) and bookkeeper (luna) respawned from advisor-brief.md + delivery-profile.md v1 + decisions.md + deferred.md + the session handoff, and the bookkeeper reconciled the git log against gates/ (every gated report has a matching commit, no gate missing one). The merged tree was verified on the merge target: 984 tests passed / 0 failed / 1 ignored across all targets, clippy -D warnings clean, fmt clean; the merged build was installed at ~/.local/bin/agentgrid. Five stale read-only capture processes left running by the previous session were stopped (two /tmp worktree probes and the installed-binary sample, whose provenance predates T19 v4). The advisor ruled the window is Ajeesh's to authorize and that T17 cannot be satisfied by fixtures, so both deletions wait on an explicit authorization request put to Ajeesh this session. | execution | 4a/4b | this session |
| 2026-09-21 | session end — awaiting Ajeesh's explicit authorization to gather the observation window (or his own window run); this is the only blocker for T14, then T17 v5, then the Milestone 4a and 4b reviews, then Milestone 6 | execution | 4a/4b | this session |
| 2026-09-21 | Ajeesh reported old sessions still visible in the TUI on the freshly installed merged build; measured from the conductor's own authorized read-only capture: inventory 500 sessions — running 0, needs_you 0, idle 484, unknown 16 — with the layout rendering 9 `unknown` tiles and 120 idle rows, i.e. exactly the stale-unknown posture question, not a regression. The same capture's divergence checker reports `successful_comparisons=492 unresolved=8 under_report=0 over_report=0 unresolved_persisting=0` on the first pass, and Ajeesh's own TUI log (/tmp/agentgrid-window.log, 17:05) reaches `unresolved_persisting=8` on a later pass — 8 sessions persist as UNRESOLVED (maintained=unknown / rest=running), which T14's permission condition forbids, so the deletion is not yet permitted; a read-only diagnostic agent is determining whether those verdicts are truthful open turns or a stale-probe artifact in the checker. Ajeesh authorized conductor-run observation windows going forward. | execution | 4a/4b | this session |
| 2026-09-21 | T13d sealed and dispatched (Milestone 4a, T14's precondition): the divergence checker's REST-side probe still carried the pre-T19 boolean collapse, so it manufactured eight persistent UNRESOLVED classifications for sessions whose newest message is a user message or which have empty history — measured on the merged tip at 2652a8e, corroborated in Ajeesh's own TUI log, and traced read-only to `checker_probe_turn` (opencode/mod.rs:1463-1479) against the ingest rule (mapper.rs:2203-2273, T19 v4). The advisor ruled the window evidence supporting-only, created the correction task as a reviewed task (report-only refine loop) rather than amending landed T13, and required the permission clause's domain to be restated: UNRESOLVED counts only attested REST evidence, unattested evidence is INCOMPARABLE, and coverage must state attested comparisons separately so zero blockers cannot be confused with zero opportunity. T14's contract was re-cut to v2 with that precondition (its v2 Review Frame is issued before dispatch); the pre-fix window capture is archived as supporting evidence at evidence/window-2026-09-21-pre-fix-capture.{md,log}. Implementer coder-t13d, reviewer reviewer-t13d, both running. | execution | 4a | this session |
| 2026-09-21 | T13d gated PASS (dcb8838) — the divergence checker now consumes the one typed reading (`latest_turn_evidence`): `UnfinishedAssistant` alone attests open, `NonAssistantMessage`/`Absent` become `INCOMPARABLE` with a shape-naming basis, `classify_divergence`/coverage/`basis`/zero-write/superseded-first untouched. Reviewer verdict PASS on acceptance 1-6: source and tests confirmed at pass 1, and after it refused to confirm acceptance 5 from its own short capture it verified the implementer's raw live stderr (`/tmp/t13d-live.err`) — four summaries with `successful_comparisons` 492→1788, `incomparable` 8→32, `unresolved`/`under_report`/`over_report`/`unresolved_persisting` all 0, and the eight formerly-misclassified sessions appearing as `INCOMPARABLE` (2 empty history, 6 non-assistant newest). Full workspace suite green (dashboard lib 831 passed / 0 failed, clippy -D warnings clean, fmt clean). No residuals, challenges, contests or deferrals. | execution | 4a | this session |
| 2026-09-21 | Ajeesh directed another merge to main — the branch was fast-forwarded `2652a8e → fa7aa14` (T13d's commit, the T14 v2 contract and its advisor Review Frame, and the run record), leaving `main` and `feat/invariant-rebuild-completion` identical. The run continues on the branch; the next step is the fresh post-fix observation window that re-derives T14's permission clauses in one record. | execution | 4a | this session |
| 2026-09-21 | Milestone 6 part 1 decomposed and dispatched: a read-only investigation established the `FirstObservedOpen` display fix's retest design (the flag is a pure function of the turn basis at `session_state/machine.rs:1531`, sole producer of the observed-open basis is `opencode/mapper.rs:1611`'s `UnfinishedAssistant` arm, and the render path blanks the age at `mosaic/view.rs:247-258`; the live server currently has no session inside the active window, so the deterministic lane carries the proof and the live lane bounds falsification) and produced the drift list for the landed invariants — six 4a-scope items across `client.md` R4 (permission backstop unstated; unknown-state cross-reference misresolves), `visuals.md` R6.7/R6.9 (the three-state annotation against the landed explicit `unknown` state; the unknown state has no R-number of its own), `layout.md` R5.3 (a status-line sentence contradicts the withholding rule) and `overview.md` R3.3 (Rule 3's positive rollup direction unstated) — with every Claude heartbeat/lease requirement correctly left describing the parked state for T17's final sync. T20 sealed with the advisor's v1 Review Frame (report-only refine loop) and dispatched to coder-t20 with reviewer-t20. | decomposition | 6 | this session |
| 2026-09-21 | Post-fix observation window on the merged tip `fa7aa14` (installed 17:23, `DASHBOARD_DISABLE_QUOTA=all agentgrid --json`, read-only, authorized by Ajeesh) — **T14's amended permission clauses are satisfied in one record**: ten divergence passes with `successful_comparisons` 492 → 4711, `incomparable` 8 → 79 (unattested, each naming its basis), `superseded` up to 210, and `unresolved`, `under_report`, `unresolved_active`, `unresolved_persisting` all zero in every pass — the eight former persistent offenders now classify `INCOMPARABLE`, and coverage distinguishes attested from unattested so zero blockers cannot be confused with zero opportunity. The Claude half of the same capture ran 20 passes with every cell `count=0` (no comparable Claude session) and therefore permits nothing for T17. Evidence: `evidence/window-2026-09-21-post-fix-capture.{md,log}`. T14 v2 dispatched on this permission to implementer coder-t14 with reviewer reviewer-t14 (report-only refine loop). | execution | 4a | this session |
| 2026-09-21 | T14 gated PASS at 7a265c0 — the OpenCode reconcile sweep and its divergence checker are deleted as one unit (6 paths, +207/−2940): the checker loop, `DIVERGENCE_CHECK_INTERVAL`, `initial_resync_done`'s watch, the transitional sweep mapper surface (SweepToken/SweepSnapshot/SweepBaseline, RestObservation::Sweep, map_sweep, the sweep fields of OpenCodeRefreshFence/SessionFence/DetailToken, and `sweep_watermark` in `can_commit_detail`), and the absence fence with its re-admission proof, each traced to the sweep/checker as sole caller. The detail fence, the permission ordering seam, the absence-tombstone plumbing (owner: the permission lane's SessionGone), and the permission backstop all survive with their owners named; `MessageFetch::NotRequested` was contested by the reviewer and retained as T19 v4 Rule 1-owned. Reactive-path suite 123 passed, dashboard lib 795 passed, `make build && make test && make clippy && make fmt` clean; the pre-existing environment-dependent `json_stream_state_change` flake reproduced once mid-run and passed on re-run and in the final gate. No change outside the opencode adapter and `client.md`. | execution | 4a | this session |
| 2026-09-21 | Deferred item 'T13 divergence checker — logging binding not fd-captured' is closed as obsolete: its subject, the checker's single `eprint!` binding, was deleted by T14. No other deferred item is resolved by the deletion. | execution | 4a | this session |
| 2026-09-21 | T20 gated PASS at 0ddd478 — Milestone 6 part 1 landed as documentation only: `client.md` R4 names the permission backstop as the sole surviving periodic REST lane and its cross-reference now resolves to the new `visuals.md` **R6.10** (the explicit `unknown` state, previously unnumbered); `visuals.md` R6.7/R6.9's three-state annotation is reconciled with the landed visible states and its open marker resolved; `layout.md` R5.3's contradictory elapsed-time sentence is corrected to the withheld-duration rule; `overview.md` R3.3 states the child-to-parent rollup in both directions. The `FirstObservedOpen` retest ran both lanes — six named tests pass (the contract's six test names were source-module shorthand and do not resolve as cargo filters; the actual nested paths are in the gate report) and a 120 s live read-only capture shows running 0, idle 484, unknown 16 in inventory and 129/120/9 in layout, every `unknown` visible and no visible `idle` — with the honest caveat that the JSON stream cannot prove the withholding because no such DTO field exists. The spec edits were reviewer-verified against code, no R-number renumbered, and no Claude heartbeat/lease text touched (T17 owns that). Reported surprises: the test-name shorthand above, and the pre-existing `json_stream_state_change` load flake (passed in isolation and in the clean second full run). | execution | 6 | this session |
| 2026-09-21 | session end — Milestone 4a done / 4b parked / Milestone 6 part 1 done, rest gated on 4b; next action: Milestone 4b is parked on T17 v5, which needs one window containing real Claude Code hook traffic — Ajeesh's authorization for the conductor to drive a short session is outstanding; alternatively the run parks with the lease and heartbeat left in place. Milestone 6 part 1 is gated at 0ddd478; the whole-run review follows 4b's outcome. Open escalations: none. | execution | 4a done / 4b parked / 6 part-1 done, rest gated on 4b | this session |
| 2026-09-21 | Milestone 4a signed off by the advisor — the OpenCode reactive liveness milestone closes with every task gated (T10, T11, T12, T13a/b/c, T13, T18, T19 v2-v4, T13d, T14) and the deletion reviewed on its own terms. Recorded condition: the post-deletion trigger is live and unconditional — one genuinely running session shown Idle or vanished reverts T14 (7a265c0) before any forward diagnosis. 4b stays parked on T17 v5 pending real Claude hook traffic. Milestone 6's 4b-independent obligations are next (spec sync for the landed invariants and the `FirstObservedOpen` retest under the landed Invariant 4a regime). | milestone | 4a | this session |
| 2026-09-21/22 | T21 sealed and dispatched (post-4a corrective, before Milestone 6's whole-run review): Ajeesh approved a posture amendment making stale unattested OpenCode observations `Idle` outside the active window `W` instead of visible `Unknown`, with `Unknown` retained inside `W` for transient unavailability. The amendment, the advisor's v1 Review Frame and the reversal trigger are recorded in `delivery-profile.md` and the contract; the advisor ruled the change must live in one shared effective classifier so TUI and JSON agree, and that the final review must revalidate 4a with it. Dispatched to coder-t21 with reviewer-t21. | decomposition | 6 | this session |
| 2026-09-22 | T21 gated PASS at 2e2185b — the approved posture amendment is implemented in the one shared effective classifier (`shell/reclassify.rs`): adapter-produced unavailable observations, observation-only opens whose evidence has aged out, and rollup-inherited uncertainty are `Unknown` strictly inside `W` and `Idle` (hidden, counted idle) at and beyond it, with R3.3's effective last update deciding the age so a live child still protects its parent; attested running turns and live permission waits untouched, no projection-local filter, both projections agreeing by construction. Live corroboration: inventory `unknown` 16 → 0 and layout `unknown` 9 → 0, the +16 moving once into `idle`, every previously-unknown record now `idle` with `visible: false` and none tiled, `running`/`needs_you` unchanged at 0/0. Full gate clean (953 tests, clippy, fmt). Deferred with a promotion trigger: `Window::All` (the `a` key) still renders `unknown` at any age, since bounding it would widen the approved posture beyond `W`. | execution | 6 | this session |
| 2026-09-22 | Milestone 4a revalidated after T21 and approved as amended by the advisor: T21 supersedes only T13c's visible-unavailable rule and T19 v3/v4's visible-Unknown-past-W outcome for the stale unattested OpenCode class, leaving T19's attestation rule, active-wait protection, rollup invariant, transport ownership, the permission exception and T14's deletion untouched. The post-deletion rollback trigger is now split by cause — a T14 transport/deletion trigger and a T21 posture trigger — so an observation caused by the accepted false-negative policy is not misread as a failed deletion. Milestone 6 now has four obligations: T17 v5/v6 implementation and its adequate live lifecycle window; the Claude-lane spec sync; the mandatory deferred Failed-tool human-wait callout; and final integration proof that T21 did not make T17's required visible `Unknown` past `W` for loss-blind-but-live Claude authority impossible — T17 must use the same shared classifier and prove both directions together, escalating if the shared surface cannot express both. T17's contract was bumped to v6 with that context and its frame is reissued before dispatch. | milestone | 4a/6 | this session |
| 2026-09-22 | session end — 4a done (as amended by T21) / 6 part-1 done + T21 done, remainder gated on 4b; next action: Milestone 6: T17 v6 implementation (frame reissued with T21 as load-bearing context) gated on one window containing the end of a real Claude Code lifecycle; then the Claude-lane spec sync, the deferred Failed-tool human-wait callout, and the final integration proof that T21 and T17's visible-Unknown-past-W requirement coexist in the one shared classifier. `Window::All` and the quota startup hang remain recorded deferrals. Open escalations: none. | execution | 4a done (as amended by T21) / 6 part-1 done + T21 done, remainder gated on 4b | this session |
