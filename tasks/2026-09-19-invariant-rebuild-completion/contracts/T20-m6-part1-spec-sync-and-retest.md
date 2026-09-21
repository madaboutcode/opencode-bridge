# T20 — Milestone 6 part 1: spec sync for the landed invariants, and the `FirstObservedOpen` retest

**Contract version** — 1 (sealed 2026-09-21). Gate: report-only (refine-loop). Dispatch is unblocked
— this is the run's next task after Milestone 4a closed.

**Review Frame (advisor, v1)** — Context: T20 closes 4a's documentation drift and re-proves the
pulled-out display fix; its risk is granting prose or evidence authority the product does not have.
Expectations: trace every amendment to landed observable behavior; give Unknown a stable requirement
and resolvable cross-references; state the permission exception, withholding, and rollup without
inventing mechanism; exclude Claude's pending sync; record all six deterministic tests and the live
capture, separating proof from vacuous bounds; stop on any source defect. Depth: full on semantic
consistency and references; reject code changes, speculative cleanup, and 4b claims.

**Why this task exists** — Milestone 6 is the run's final consistency audit. Its obligations that
depend on Milestone 4b (the Claude heartbeat/lease wording) cannot be done while 4b is parked on
T17 v5, but two are due now. First, four spec defects remain where the specs misdescribe what has
already landed on `main`. Second, the run owes a retest of the standalone `FirstObservedOpen`
display fix (commit `2beb1e8`, "Withhold displayed duration for FirstObservedOpen-basis sessions"):
when Ajeesh pulled that fix out of this run, the record attached the obligation "once Invariant 4
lands, re-verify this fix still holds under the reconnect-handshake regime — the basis-kind
distinction this fix introduces must survive Invariant 4's rewrite of how/when
`FirstObservedOpen` sessions arise." Invariant 4a has landed and closed; the retest is due.

**Preconditions** — Milestone 4a closed with the advisor's sign-off (2026-09-21), T14 gated at
`7a265c0`, T19 v4 gated at `f8fd0ae`, and the T13d checker correction gated at `dcb8838`.

**Facts the task builds on** (read-only investigation, 2026-09-21; verify before editing):

- The fix is a machine-derived flag: `AttentionState::{Running,Stale}` carry
  `turn_start_is_exact` (`crates/dashboard/src/snapshot.rs:159`, `:173`), produced only by
  `SessionState::attention()` as `matches!(turn_basis, TurnBasis::EventStarted(_))`
  (`crates/dashboard/src/session_state/machine.rs:1531`), forwarded through `Running → Stale` and
  the R6 parent promotion and child rollup (`crates/dashboard/src/shell/reclassify.rs:148-162`,
  `:275-283`, `:375-381`), and consumed by the render path, which blanks the age string when the
  basis is inexact (`crates/dashboard/src/mosaic/view.rs:182-197`, `:247-258`;
  `crates/dashboard/src/mosaic/block.rs:175-184`).
- Under the landed regime the only producer of `TurnBasis::FirstObservedOpen` is
  `apply_observed_turn`'s `OpenNow` branch (`machine.rs:1091-1098`), reached only from
  `Phase::Idle`, and the only producer of `ObservedTurn::OpenNow` is the mapper's
  `LatestTurnEvidence::UnfinishedAssistant` arm (`crates/dashboard/src/opencode/mapper.rs:1611`);
  the root wire reading is `latest_turn_evidence`
  (`crates/opencode-client/src/opencode.rs:344-356`). The old default-open path is gone. So no
  current path sets the flag wrongly; the risk the retest guards is a future change to that
  taxonomy, not a present defect.
- The withholding has **no** `--json` representation and none can exist: the layout DTO carries no
  display-age field (`crates/dashboard/src/json_stream/dto.rs:194-200`, and `:116-119` explains
  that `last_activity_age_secs` is a different quantity). Any claim that a `--json` capture proves
  the withheld rendering is vacuous. The withheld rendering is proven by the deterministic lane
  below; the live lane can only bound the class's falsification.

**Boundaries** — owns (spec text and evidence only):

1. `docs/specs/dashboard/client.md` — **R4**: name the one periodic REST lane that survives T14 —
   the permission backstop (`PERMISSION_RECONCILE_INTERVAL`, `run_permission_reconcile_loop`,
   `crates/dashboard/src/opencode/mod.rs:92-96`, `:283-339`) — stated as the only periodic
   reconciliation lane.
2. `docs/specs/dashboard/client.md` — **R4** cross-reference at `:509-510`: the explicit `unknown`
   state is referred to `visuals.md` R6.9, which specifies the *stale* badge. Point it at the
   unknown state's own requirement (item 5).
3. `docs/specs/dashboard/visuals.md` — **R6.7 / R6.9**: resolve the `[CONFIRMED FINAL]` "exactly one
   of three states" annotation against the landed explicit `unknown` state, which is a visible state
   distinct from running, stale and idle.
4. `docs/specs/dashboard/layout.md` — **R5.3**, status-line elapsed-time forms: the sentence saying a
   missed turn-start "counts from the first time agentgrid observed the turn open" contradicts the
   withholding rule stated in the same requirement; correct it so the displayed-duration rule matches
   the code.
5. `docs/specs/dashboard/visuals.md` — give the explicit `unknown` state its **own R-number** (its
   rendering is already specified in that file's trailing "Explicitly unknown session state"
   section: `?` glyph, dim, the word `unknown`, `current turn unavailable`, tiled and visible,
   distinct from the global `opencode-degraded` label — `crates/dashboard/src/mosaic/block.rs:641-645`),
   so the cross-reference in item 2 resolves. Choose the number per the file's own scheme.
6. `docs/specs/dashboard/overview.md` — **R3.3**: state T19 Rule 3's rollup in both directions — a
   parent with an uncertain or expired child rolls up to **visible `Unknown`**, and is never promoted
   to `Running`. (`layout.md`'s trailing section already states the "never promotes" half; the
   positive direction is unstated in `overview.md`.)
7. Retest evidence, recorded in the gate report: the deterministic lane's exact test names and
   results, and the live lane's observations and caveat.
8. `docs/specs/CLAUDE.md` — **only if** the new R-number for the explicit `unknown` state makes the
   R-number allocation table's `visuals.md` row stale (it currently lists `R6, R6.1-R6.3, R6.7,
   R6.8`), update that row to match. That table is the spec set's own convention index and is
   otherwise out of scope; if the new number needs no table change, leave the file untouched and say
   so in the gate report.

**must not touch** — every requirement that describes the Claude heartbeat or the lease
(`docs/specs/dashboard/claude.md` R16/R17, `visuals.md` R6.9's *stale* badge text as it concerns
lease expiry, `overview.md` R3.4's conditional-republish paragraph, `client.md` R1.4's Claude-lane
heartbeat attribution): those are T17's final sync and must keep describing the parked state.
`interactions.md` is out of scope. **No source code** — this is spec text and evidence. If either
retest lane reveals a code defect, stop and report rather than fixing it here. Never renumber an
existing R-number (repo `CLAUDE.md`); never invent a claim the code does not support.

Required behavior:

1. **Spec edits are exactly the six items above**, each citing the R-number(s) it touches, each
   traceable to the code path that justifies it, and each written to describe consumer-observable
   behavior rather than internals (`docs/specs/CLAUDE.md`).
2. **Deterministic retest lane (the positive control).** Run, and record by exact name and result,
   the six tests that exercise the fix and its boundary:
   `mosaic::view_tests::first_observed_open_basis_withholds_the_displayed_age`,
   `mosaic::view_tests::first_observed_open_basis_still_computes_a_real_age_secs`,
   `session_state::machine_tests::rest_only_observed_open_turn_is_not_an_exact_basis`,
   `session_state::machine_tests::event_started_turn_is_an_exact_basis`,
   `shell::reclassify_lease_tests::observation_only_open_becomes_visible_unknown_past_the_window_on_both_projections`,
   `shell::reclassify_lease_tests::event_attested_turn_stays_running_past_the_window_until_a_terminal_closes_it`.
   If any is missing or fails, that is a finding to report (escalate — no source fix here).
3. **Live retest lane (read-only, authorized).** With the built binary,
   `DASHBOARD_DISABLE_QUOTA=all agentgrid --json` against the live opencode2 server for about two
   minutes, checking in every snapshot record: `counts.running == 0`; no session older than the
   active window classified `running`; every `unknown` co-occurs with `visible: true`; no `idle`
   co-occurs with `visible: true`; no tiled row `running`. Record the raw counts.
4. **Record the caveat, verbatim in substance:** the JSON lane cannot observe the withheld duration
   because no such field exists; it bounds the class's falsification only. The withheld rendering is
   proven by lane 2 (deterministic). Do not present the live lane as proof of the withholding.
5. **Report the PLAN discrepancy found in the investigation** — PLAN's milestone text says the fix
   "covers the TUI render path and the `--json` DTO", which is vacuous on the DTO side — as a note in
   the gate report; the conductor owns that text and will correct it.

**Conventions** — repo `CLAUDE.md` (spec R-numbers are stable identifiers, cited never renumbered;
specs describe consumer-observable behavior) and `docs/specs/CLAUDE.md` (read it first; it gates any
spec write). `make build && make test && make clippy && make fmt` must stay clean. Skills:
`code-quality`, `writing-specs`.

**Acceptance — done when**:

1. All six spec items are fixed, each with the code path that justifies it, no R-number renumbered,
   no 4b-scope text altered.
2. Every change is limited to the four named spec files, `docs/specs/CLAUDE.md`'s allocation row only
   if item 8 requires it, and the gate report.
3. The deterministic lane's six tests are recorded by name with results, all passing.
4. The live lane's raw observations are pasted, with the caveat and the counts from the final record.
5. Nothing in the diff asserts a claim the code cannot support — in particular the unknown-state
   R-number describes observable behavior, and the layout.md correction matches
   `mosaic/view.rs`/`block.rs`.
6. The PLAN discrepancy and any retest surprise are reported in the gate report.
7. `make build && make test && make clippy && make fmt` clean (no source change expected; the gate is
   a regression check).

**Dependencies** — after Milestone 4a's sign-off and T14 (`7a265c0`). Independent of T17: this task
deliberately leaves every Claude-lane requirement describing the parked state. Milestone 6's remaining
obligations (the whole-run review, and the final Claude-lane sync with the T19 `Failed`-tool
human-wait call-out) follow once Milestone 4b unparks.
