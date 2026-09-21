# T19 — gate report

**Conformance:** **yes** — the reviewer's explicit pass-2 verdict: "Conformance: YES. Defect findings:
none above depth line." Verified against contract v2's general invariant, its 11 required behaviours,
its 10 acceptance criteria, its owns/must-not-touch boundaries and its binding rollback trigger.
**Calibration:** delivery profile **v1** · contract / Review Frame **v2** (v1's stopped loop earned the
reproduction only; this gate is a fresh full pass, pass count reset).
**Passes:** 2.

- **Pass 1** (fresh, over the complete v2 candidate) — two HIGH findings, both resolved in-loop:
  (1) *`mapper.rs` "CONTRACT block + DESIGN.md"* — no `opencode/DESIGN.md` exists (only `claude/`,
  `logging/`, crate root); the contract line was corrected in place by the conductor as an editorial
  fix, the obligation is the module `CONTRACT` block, which is edited, and no doc was created. The
  reviewer withdrew the finding after re-reading the corrected contract. I also briefly edited
  `tasks/2026-09-08-session-state-machine.design.md` and **reverted that entirely** — `git diff` for it
  is empty — per the same correction.
  (2) *Normative `client.md` left stale* — confirmed real and fixed: every passage presenting the
  heartbeat as the reason an **OpenCode** session stays visible/current/classified is rewritten, and
  passages that are still true of **Claude** are explicitly scoped to the Claude lane rather than
  deleted. Full line-by-line list below.
- **Pass 2** (verification + fresh scan of the changed areas) — fixes confirmed landed; "no residual
  OpenCode heartbeat wording in `mapper.rs`"; "constructor migration, shared classifier,
  active/closed/timed directions, both projections, resync outcomes, Claude non-regression, JSON DTO
  shape, deferred `Failed`-tool item, and lane ownership all conform from inspected code/tests".
  No findings above the depth line.

**Residuals:** none.

**Challenges:** none outstanding. v1's escalation (the `NeedsYou`/`Running` modelling gap found by
probe against the v1 rule) is closed by contract v2 and recorded in `escalation-T19.md`; the v2
mechanism was then delivered as specified.

**Contested:** none.

**Deferred:** the `Failed`-tool wait, recorded not fixed (also appended to `deferred.md`): scenario —
a correlated tool finishes `Failed` while the wait and/or turn persist (`machine.rs:1249` clears only
on `Succeeded`); consequence — a possibly stale `NeedsYou` can remain, and under the amended rule a
*live* open turn behind a doomed wait now stays visible past `W` where `W` previously aged it out;
assumption — failure does not prove the human request resolved; promotion trigger — spec/harness
evidence that failure terminates the request, or a live stale-permission observation. Must be called
out at Milestone 6; does not block T19. **Source task:** T19.

---

## Required-behaviour evidence

### Behavior 9 — current-caller inventory (T17's prerequisite)

After this change **no OpenCode runtime caller** of `PublicationShell::heartbeat_tick` /
`heartbeat_tick_with` / the scheduler / its corrective publication remains. Verified by reading every
remaining call site in the tree:

| Caller | Kind | Status |
|---|---|---|
| `opencode/mod.rs` spawn → `run_heartbeat_loop` → `mapper.heartbeat_tick` | runtime | **deleted** by this change |
| `claude/mod.rs:455` interval → `:536` arm → `claude/mapper.rs:1061` → `publication.rs:1079` `heartbeat_tick_with` | runtime | **remaining — Claude lane only** |
| `session_state/publication_tests.rs`, `session_state/dismissal_regression_tests.rs` | the scheduler's own tests | remaining (T17's to delete) |
| `claude/mapper_tests.rs:863`, `claude/mod_tests.rs` (`open_turn_heartbeats_through_the_adapter`) | Claude tests | remaining (T17's) |
| `logging/mod.rs` `log_heartbeat_republish` doc | log seam | remaining; still serves the Claude lane |

No dead runtime caller exists. `HEARTBEAT_INTERVAL`'s only remaining appearance under `opencode/` is as
a *duration* inside a T19 test.

### Behavior 8 — what the amended `W` rule changes for Claude

**Nothing beyond the shared `NeedsYou` case, and nothing observable.** Two independent reasons:

1. Lease-expired (the contract's own argument): the lease pass runs before the `W` arm, so a
   lease-governed badge whose lease stopped vouching is demoted by the lease, never exempted.
   Pinned by `claude_lease_expiry_still_demotes_under_the_new_w_arm_rule` (`Stale` inside `W`, not
   `Running`; demoted past `W`) plus a compile-time `assert!` of `MAX_LIFETIME_MILLIS < 15 * 60_000`.
2. Lease-valid (the case the contract's arithmetic does *not* cover, since `MIN_MINUTES = 1` makes
   `W < 10 min` reachable): Claude's own heartbeat lane is untouched and is the existing mechanism
   that already kept a lease-valid open turn/tool fresh, so such a session was already immune to `W`.
   The amended rule reproduces that outcome by a different route; no behaviour changes.
   `claude/mod_tests.rs::open_turn_heartbeats_through_the_adapter` still passes unchanged, which is
   the evidence that the lane still does its job.

### Acceptance 8 — JSON wire shape

No field added, no `SCHEMA_VERSION` change (`git diff` contains zero `SCHEMA_VERSION` lines). The rule
lives on `SessionSnapshot`, upstream of DTO mapping; `dto::from_attention`/`from_observation` are
untouched, and the R47 agreement test still passes.

### `json_stream/change_detect.rs` — test fixtures only, line by line

`git diff` for this file is 16 insertions / 18 deletions, **all inside `#[cfg(test)] mod tests`**
(first test line 325; the module starts at line 64). No production line, no wire field, no
`SCHEMA_VERSION`.

- `r33_aggregate_count_change_triggers_emit` (`:328`): `NeedsYou` literal → `needs_you_at(..)` —
  constructor migration for the new field; fixture values identical.
- `r47_window_demotion_agrees_between_inventory_and_layout_projections` (`:560`, `:569`, `:583`):
  same migration; the test's meaning (a stale `NeedsYou` demotes, the recent one does not) is
  unchanged because `needs_you_at` builds exactly the non-live basis the closed-verdict producer
  builds.
- `r34_session_crossing_window_boundary_triggers_emit` (`:496-505`): the fixture was
  `AttentionState::running_at(last_updated)` — an *untimed* running basis, which the amended `W` no
  longer demotes. The emission claim ("aging past the cutoff must change the classification facet")
  is now stated over `needs_you_at(NeedsKind::Nudge, last_updated)`, a session `W` still demotes. Two
  comment lines added to say why.
- `r35_window_value_change_triggers_emit` (`:666-675`): identical migration and reason for the
  window-width claim.

### Spec sync — every line touched, and every line deliberately left

Touched:

| Spec / line | Change |
|---|---|
| `overview.md` R3 (`:108-116`) | added the liveness exception: a session is active within `W` **or while its adapter is still vouching for it** (R3.4) |
| `overview.md` R3.4 (`:164-223`) | the contrary rule ("`W` is the sole … authority … Nothing an adapter reports exempts a session from `W`") replaced with the amended rule + a scenario for both directions; the REST-observation paragraph now says an open-turn observation still vouches and only cannot fabricate freshness; the synthetic-update text is scoped to adapters that keep vouching that way, and keeps its original scenario |
| `client.md` R1.3 (`:137-141`) | heartbeat publication reason explicitly attributed to the Claude lane |
| `client.md` R1.3 (`:150-151`) | "a synthetic heartbeat (the Claude lane's) … do not advance it" |
| `client.md` R1.3 (`:161-162`) | "an eligible synthetic heartbeat (the Claude lane's) uses its firing time" |
| `client.md` R1.3 (`:188-192`) | activity-revision scenario restated over "an adapter that keeps a turn's vouching alive by periodic updates" |
| `client.md` R1.7 (`:305-314`) | eligibility clause names the Claude lane as the mechanism; the open-turn exception now says it stays **visible** until its terminal and needs no periodic publication since T19 |
| `client.md` R1.7 (`:336-344`) | synthetic-snapshot generation scoped to the Claude lane; one sentence added for the no-publication case |
| `client.md` R4.1 (`:579-589`) | **the OpenCode-specific falsehood**: the badge is decided through the still-open turn it masks, and the session stays visible with no republished snapshot and no refreshed timestamp until an authoritative close |

Deliberately left (each is still true, and is Claude's or T17's to change):

| Spec / line | Why left |
|---|---|
| `client.md` R1.3 `:164-166`, `:194-197` | heartbeat deadline/enqueue mechanics that still exist for Claude; they follow the sentence that establishes whose lane it is |
| `client.md` R1.7 `:328-329` | the T16 comparison "leaves the lease and 30-second heartbeat authoritative" — Claude's lease/heartbeat; T17 owns removing it |
| `client.md` R1.7 `:346` | "heartbeats do not reopen that dismissal" — true of Claude's lane; the dismissal rule is untouched |
| `client.md` `:421-422` | inside the Claude adapter section; still true there |
| `claude/DESIGN.md` `:18`, `:164-166`, `:342-343`, `:354-355` | prose naming the badge the Claude mapping produces ("alongside `NeedsYou { kind: Permission }`"), not the shared variant's field list, and historical/behavioural statements about the Claude mapper; editing them would falsify history. The authoritative shape doc is the variant's own doc in `snapshot.rs`, which this change amends. Flagged explicitly to the reviewer in pass 2; not contested. |
| `visuals.md` R6.9 | describes the lease-expiry `stale` badge for a lease-governed harness — unchanged by T19 (OpenCode has no lease and never renders `stale`) |

### Boundary notes

- `opencode/DESIGN.md` does not exist; that half of the contract's mapper clause was vacuous (corrected
  in the contract in place).
- `shell/reclassify.rs` has no `CONTRACT` block; the module doc carries its guarantees and was updated.
- Files outside the enumerated owns list that this change necessarily touched, all **mechanical
  constructor/pattern migration for the new `NeedsYou` field** (v2 requires migrating every
  constructor explicitly, with no defaults and no `..` silent fills), each with an inline comment
  saying so: `json_stream/dto.rs`, `mosaic/fixtures.rs`, `mosaic/view.rs`, `mosaic/view_tests.rs`,
  `claude/mapper_tests.rs`, `claude/mod_tests.rs`, `tests/claude_adapter.rs`. Two of them could not
  keep exact-equality assertions (a test outside the crate cannot construct a `LivenessBasis`, and a
  real machine's basis is not a fixture value), so those four sites now assert badge identity
  (`kind`/`turn_ended`) and, where the case is about it, the basis's category — strictly more
  specific than the old whole-value comparison for the live cases. The `dependency` of that migration
  is the same class as the T05 calibration entry in `decisions.md`: mechanically forced by an owned
  change, not a widening of scope.
- `session_state`/`snapshot.rs` **were** touched — by v2's explicit owns list, not by improvisation.
  Reducers, freshness semantics, lease/eligibility logic, `heartbeat_eligible*`, `is_running`,
  admission policy, `inventory.counts`, the JSON classification/visibility rules and the mosaic
  weights are untouched.

## Verification

- `make build` clean · `make test` exits 0 · `make clippy` clean (`-D warnings`, no
  `large_enum_variant` on the grown variant) · `make fmt` clean.
- `make test` totals: dashboard lib **820 passed / 0 failed**; `claude_adapter` 8, `claude_ingress` 77
  (1 ignored), `claude_runtime` 20, `json_stream_cli` 2, `json_stream_failure` 3,
  `json_stream_shutdown` 3, `json_stream_state_change` 2, `opencode_bridge` 29, `opencode_client` 10,
  doc-tests 0 — 0 failures workspace-wide.
- Acceptance-mapped tests: no-publication on a virtual clock
  (`opencode_publishes_nothing_on_the_clock_across_two_heartbeat_intervals`, both eligible
  populations, badges and `activity_revision` unchanged, permission lane's REST passes counted so the
  silence cannot pass vacuously); untimed active wait past `W` on both projections
  (`untimed_active_wait_stays_needs_you_past_the_window_on_both_projections`, with the
  `heartbeat_eligible` precondition that records the deleted lane would have republished it);
  closed-verdict demotion on both projections
  (`closed_verdict_needs_you_demotes_past_the_window_on_both_projections`,
  `closed_verdict_needs_you_carries_a_non_live_basis`); timed directions
  (`lease_bound_active_wait_stays_visible_inside_its_lease_and_demotes_after_expiry`,
  `claude_lease_expiry_still_demotes_under_the_new_w_arm_rule`,
  `running_with_current_liveness_is_not_age_demoted`); no false positive elsewhere
  (`open_turn_survives_the_window_while_a_quiet_session_still_demotes_on_both_projections`,
  `session_older_than_window_becomes_idle`); the three resync outcomes
  (`resync_says_open_keeps_the_turn_visible_past_the_window`,
  `resync_says_closed_demotes_and_is_not_visible`,
  `resync_unobservable_turn_is_unknown_and_never_gone`).
