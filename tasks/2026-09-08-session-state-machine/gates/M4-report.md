# M4 — integration, migration, regression (final milestone)

**Milestone:** M4
**Run branch:** `feature/session-state-machine`
**Verdict:** signed off
**Advisor:** `sol`, 2026-09-09

## Gated tasks

- T09 corrective sweep-completeness predicate fix — `d5f972a`, individually
  green and closed. `gates/T09-report.md`.
- T08 live adapter migration — `a66d201` (original `64130e3` + post-T09-
  rebase test fix), individually green and closed. `gates/T08-report.md`.

## Sequencing

T08's own diff gated clean (independent reviewer PASS, all 8 acceptance
criteria) before T09 existed. While wiring T08 live, the implementer
surfaced a real production defect in T06's sealed `map_sweep`: it checked
the requested `limit` value (a compile-time constant, always `500` from the
one real caller) instead of the returned `sessions.len()`, permanently
disabling sweep-driven absence `Gone`. The advisor ruled this non-deferrable
against the release bar's "no regression" requirement and authorized
corrective T09, mirroring the T07-before-M3 precedent — a narrow scoped fix
ahead of a blocked gate, not a rework of green internals.

The escalation's evidence went through one correction: an initial claim
citing server-source behavior from an unrelated open-source `opencode` v1
project (wrong codebase — this product targets `opencode2`, closed, no
local source) was retracted before any contract was written on it. The
actual, sound basis is this run's own pre-existing design doc
(`tasks/2026-09-08-session-state-machine.design.md` line ~807-808), which
already specified `len == 500` (the returned count) as the capped/incomplete
signal — T06's sealed contract carried this forward only as ambiguous
shorthand, and the implementation checked the wrong field. The
reclassification changed the diagnosis, not the disposition or corrective
scope. Full adjudication: `decisions.md`, two 2026-09-09 entries.

T09 landed first (`d5f972a`, fast-forward). Merging it into T08's workspace
before landing (per the run's parallel-landing protocol) surfaced one more
casualty: T08's own test
(`admit_route_completes_a_rest_proven_re_admission_with_a_fresh_key`) had
used a degenerate `limit: 0` value to force the *old, buggy* predicate's
"complete" branch. Fixed test-only (`a66d201`), no production code touched,
confirmed by the conductor via independent diff read and rerun before
landing. Both tasks are now on the run branch.

## Fit outcome

A fresh milestone-fit reviewer (no prior involvement in T08/T09)
independently confirmed:

- **Decomposition holds.** T08 and T09 have disjoint file ownership; the
  corrective-task insertion follows the T07-before-M3 precedent rather than
  reworking green internals.
- **No duplicated responsibility.** Both adapter runtimes call only sealed
  T05/T06/T07 APIs (`map_and_publish`, `publish_output`, `heartbeat_tick`,
  `allocate_key`/`admit_with_key`); no direct registry/reducer access, no
  generic `PublicationOutput` resolution, no diagnostic-based acceptance
  inference.
- **Seams connect as assumed.** Traced the live OpenCode sweep call site
  (`run_reconcile_sweep`) directly into T09's corrected `complete =
  sessions.len() < limit` predicate in code — the `limit: 500` constant and
  real returned session count flow through unmodified.
  All six superseded legacy files (`claude/state.rs`, `claude/state_tests.rs`,
  `opencode/action_line.rs`, `opencode/reconcile.rs`,
  `opencode/reconcile_tests.rs`, `opencode/session_state.rs`) are gone with
  no stale module references.
- **Independent build verification.** `make build && make test && make
  clippy && make fmt` all pass on the landed state (685 tests, 0 failures).

## Known limitation / follow-up

No integration-level test yet asserts that the real, live-wired OpenCode
sweep path emits `SessionEvent::Gone` on absence end-to-end (mapper output
through `publish_output` to the channel). T09's fix and its tests exercise
the exact production `limit: 500` value with returned counts both below and
at the limit — the precise numeric shape that made the original defect
invisible — so the failure mode that actually escaped review (a predicate
unreachable against real caller values) is now directly covered at the
mapper level. A live-wired end-to-end assertion would catch a different
failure class (plumbing between mapper output and the publication boundary),
and T07's sealed exactly-once path plus T08's "every output uses
`publish_output`" evidence already bound that surface.

Advisor disposition: defense-in-depth, not a sign-off blocker; no T10.
Candidate for a future hardening task, not required for this release's
supported workflows. Recorded here so it does not evaporate into a chat log
— this exact shape (a predicate that compiles and passes unit review but is
unreachable against real caller values) already escaped four T06 review
passes once.

## Retained deferrals

Unchanged, 6 items (5 approved deferrals + the T02 `state.rs`-clobber item,
resolved by T08's Acceptance §5 legacy removal, not newly added). No
promotions at this milestone.

## Run status

M4 is this run's final milestone. With this sign-off, all four milestones
(M1–M4) are closed. Merge to `main` is the user's decision per the run's Git
Policy — not a task-runner or advisor action.
