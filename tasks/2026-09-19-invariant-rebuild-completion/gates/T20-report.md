# T20 — gate report

**Conformance:** yes — reviewer's explicit pass-2 verdict: "R6.7/R6.9/R6.10
semantics, layout R5.3, overview R3.3, allocation row all align with code and
contract. Final disposition PASS." All seven acceptance items met.

**Calibration:** delivery profile version 1 · contract / Review Frame version 1
(advisor Review Frame v1 operative; no addendum to the frame — the contract's
boundary item 8 addendum added mid-flight is addressed below).
**Passes:** 2.
- Pass 1 — six contract items fixed (+ addendum item 8). One finding: internal
  identifiers (`PERMISSION_RECONCILE_INTERVAL`, `run_permission_reconcile_loop`)
  leaked into consumer-facing `client.md` R4 prose, against `docs/specs/
  CLAUDE.md`'s consumer lens → removed; two further leaked identifiers in the
  other amendments (`FirstObservedOpen` in `layout.md`, "T19 Rule 3" in
  `overview.md`) also removed, traceability kept here.
- Pass 2 — reviewer verified the fix landed and ran one fresh scan of the
  changed areas. No contestation, no above-line findings.

**Residuals:** none.
**Challenges:** none.
**Contested:** none.

## Changes (all four named spec files + the index row; no source code)

1. **`docs/specs/dashboard/client.md` R4** — the "no periodic reconciliation
   sweep" sentence now names the permission backstop as the sole surviving
   periodic REST lane (permission-only, ~60s cadence; never re-lists sessions,
   restores turn state, or fabricates freshness). Trace: `opencode/mod.rs:92-96`
   (`PERMISSION_RECONCILE_INTERVAL`, with its own comment "The sole periodic
   REST backstop retained after sweep retirement"), `:283-339`
   (`run_permission_reconcile_loop`, calls only `get_permissions`).
2. **`docs/specs/dashboard/client.md` R4 cross-reference** at the "explicit
   unknown state" sentence — retargeted from `visuals.md` R6.9 (the *stale*
   badge) to the unknown state's own new requirement, `visuals.md` R6.10.
3. **`docs/specs/dashboard/visuals.md` R6.7 / R6.9** — R6.7's `[CONFIRMED FINAL]`
   "exactly one of three states" annotation is amended to three **attention**
   states plus a "Superseded in part" note naming the two landed visible
   non-attention states (`unknown` R6.10, `stale` R6.9). R6.9's `[REVIEW: OPEN]`
   marker (which recorded the conflict as unresolved) is resolved, cross-linking
   the widened model; R6.9's badge text and lease-expiry sentence are untouched
   (T17's pending sync). Trace: the landed State set and the reclassify
   demotion (`shell/reclassify.rs`), plus R6.10 below.
4. **`docs/specs/dashboard/layout.md` R5.3** ("Status line forms") — the
   contradictory "running … from the first time agentgrid observed the turn
   open when the start event was missed" is corrected to state the displayed
   duration is withheld entirely when the turn's start basis is a REST
   observation. Trace: `mosaic/view.rs:247-258` (`age` is `String::new()` when
   `basis_is_exact` is false), `mosaic/block.rs:174-184` (`glyph_and_age` omits
   the trailing age), matching the withholding rule R6.7 already states and the
   regime table in the same file.
5. **`docs/specs/dashboard/visuals.md` — explicit `unknown` state given R6.10.**
   The trailing "Explicitly unknown session state" section becomes requirement
   R6.10 with its co-located scenario, resolving item 2's cross-reference. Trace:
   `mosaic/block.rs:639-645` (`current turn unavailable` line), `:191` (word
   `unknown`), `:205` (`?` glyph), `:96` (dim `TEXT_DIM`), and
   `json_stream/comparable.rs:212` (`visible = state != Idle`, so an unknown
   session is visible). Next integer after R6.9 per the file's own scheme; no
   existing R-number renumbered.
6. **`docs/specs/dashboard/overview.md` R3.3** — adds the child→parent attention
   rollup in both directions: an open-attested child shows the parent `running`;
   an uncertain or expired child rolls up to the visible `unknown` state and is
   **never** promoted to `running`. Trace: `shell/reclassify.rs:366-384`
   (`child_rollup`: `Unavailable` child → `ChildRollup::Unknown`), `:269-300`
   (parent with `Idle` attention becomes `ObservationStatus::Unavailable`;
   parent's own current attention never overwritten), `:223-239` (the invariant:
   aggregation may preserve or weaken a child's certainty, never strengthen
   `Unknown` into `Running`).
7. **Addendum item 8 — `docs/specs/CLAUDE.md` allocation row.** The new R6.10
   makes the `visuals.md` row stale, so it is updated: `R6, R6.1-R6.3, R6.7,
   R6.8` → `R6, R6.1-R6.3, R6.7-R6.10` (the old row already omitted R6.9). The
   same originally-stale row in `overview.md`'s in-file table is **not** touched
   — addendum item 8 permits only `docs/specs/CLAUDE.md`'s row.

No requirement describing the Claude heartbeat or the lease was altered
(`claude.md` R16/R17, `visuals.md` R6.9's stale badge text, `overview.md` R3.4,
`client.md` R1.4); T17 owns that sync. `interactions.md` untouched. No source
file changed.

## Deterministic retest lane (the positive control)

Six tests, run individually with `cargo test -p dashboard --lib -- --exact`,
each `1 passed; 0 failed`:

| Test (actual runnable path) | Result |
|---|---|
| `mosaic::view::tests::first_observed_open_basis_withholds_the_displayed_age` | ok |
| `mosaic::view::tests::first_observed_open_basis_still_computes_a_real_age_secs` | ok |
| `session_state::machine::tests::rest_only_observed_open_turn_is_not_an_exact_basis` | ok |
| `session_state::machine::tests::event_started_turn_is_an_exact_basis` | ok |
| `shell::reclassify::lease_tests::observation_only_open_becomes_visible_unknown_past_the_window_on_both_projections` | ok |
| `shell::reclassify::lease_tests::event_attested_turn_stays_running_past_the_window_until_a_terminal_closes_it` | ok |

The contract names these tests by their source-file module shorthand
(`mosaic::view_tests::…`, `session_state::machine_tests::…`,
`shell::reclassify_lease_tests::…`); those strings do **not** resolve as
`cargo test` filters because the modules are `#[path]`-included under nested
names. The table above gives the actual runnable paths — same six tests.

## Live retest lane (read-only, authorized)

`DASHBOARD_DISABLE_QUOTA=all agentgrid --json` against the live opencode2
server for ~120s (the installed binary, current with `main`, not reinstalled;
no TUI killed). Captured NDJSON: 3 `snapshot` records (sequence 1, 2, 3) and 1
`shutdown` record.

Raw observations, final record (sequence 3):

- `inventory.counts`: projects 29 · sessions 500 · running **0** · needs_you 0 · idle 484 · unknown **16**
- `layout.counts`: projects 29 · sessions 129 · running **0** · needs_you 0 · idle 120 · unknown **9**

Checks, per the contract:

- `counts.running == 0` — true in both projections, every record.
- no session older than the active window (`W` = 900s) classified `running` — 0 such sessions.
- every `unknown` co-occurs with `visible: true` — 16/16 (inventory), 9/9 (layout).
- no `idle` co-occurs with `visible: true` — 0 violations.
- no tiled row `running` — 0.

(Reviewer's independent longer run observed the same final numbers: inventory
running 0 / idle 484 / unknown 16; layout running 0 / idle 120 / unknown 9.)

**Caveat, verbatim in substance:** the JSON lane cannot observe the withheld
duration because no such field exists; it bounds the class's falsification
only. The withheld rendering is proven by lane 2 (deterministic). The live lane
is not presented as proof of the withholding.

## PLAN discrepancy

PLAN's milestone text previously said the fix "covers the TUI render path and
the `--json` DTO" — vacuous on the DTO side, since the layout DTO carries no
display-duration field (`json_stream/dto.rs:194-200`; `last_activity_age_secs`
at `:116-119` is a different quantity). The discrepancy is **reported only**:
PLAN.md is the conductor's text, and it is already modified in the working
tree (unstaged) with the correction ("the `--json` DTO has no display-duration
field at all … The earlier 'covers the `--json` DTO' wording was vacuous"). No
action taken here.

## Surprises

1. **Test-name shorthand** (above): the contract's six names are source-file
   module names, not `cargo test` filters. No test missing; all six ran.
2. **`make test` load flake.** The first full run of
   `make build && make test && make clippy && make fmt` failed at
   `json_stream_state_change::idling_through_a_wake_interval_with_no_change_emits_no_second_line`
   (a timing test: "expected no second line while idle, got …"), which
   short-circuited clippy/fmt. The test passes in isolation and passed in the
   second full run. This is a pre-existing timing flake in a docs-only change's
   tree (`decisions.md` 2026-09-19 already records two pre-existing failures in
   that file); no source file was touched by T20, so the change cannot affect
   it. **Second full run: clean.**

## Regression check

`make build && make test && make clippy && make fmt` — **clean** (exit 0): 13
test-target summaries all `ok` / 0 failed; `cargo clippy --all-targets --
-D warnings` clean; `cargo fmt --check` clean. (As no source changed, this is
the gate's regression check, not a proof of the spec edits.)
