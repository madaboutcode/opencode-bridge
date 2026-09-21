# T21 — gate report

**Conformance:** **yes** — the reviewer's own verdict (`reviewer-t21`, luna): *"disposition: pass"*, with
each acceptance item confirmed separately — single shared classifier, cross-projection agreement,
`W` boundary, per-evidence classes, rollup, stale observation-only open, untouched liveness, spec/profile
sync, and the live counts. Nothing above the depth line; its one finding was explicitly below it.
**Calibration:** delivery profile **v1** (the version carrying the approved 2026-09-21/22
"stale unattested OpenCode observations" amendment) · contract / Review Frame **v1**. The contract's
stated version and the attached frame version were checked equal before implementation, and the
reviewer was pointed at those same two files rather than at a restatement.
**Passes:** **1**.

- **Pass 1** (complete candidate → reviewed against contract v1) — no findings above the depth line, so
  no second pass was opened. The one low finding the reviewer raised was documentation-only:
  `json_stream/dto.rs`'s `SessionState` doc said `Unknown` "is not folded into `Idle`" with no inside-`W`
  qualifier (behaviour correct, wording stale). Fixed in the same pass — `dto.rs:37-41` now states that
  the marker is rendered as itself inside the window and that the shared classifier emits `Idle` once
  the evidence has aged out. The reviewer re-checked that edit specifically ("Confirmed dto.rs:37-41 edit
  landed … no misstatement") without a fresh scan, per the loop's stop-before-pass-2 rule.

**Residuals:** none.

**Challenges:** none. No profile or Review Frame challenge was raised, and none is made here; the approved
amendment and frame v1 were treated as operative throughout.
**Contested:** none. No reviewer finding was downgraded or dropped — the single finding was accepted and
fixed, not contested.
**Deferred:** one item, appended to `deferred.md`:

> **T21 show-all (`a`) still renders `unknown` at any age.** `Window::All` means "every session counts as
> active regardless of age" and reclassifies nothing, so a days-old unattestable session still renders as a
> visible `unknown` tile in show-all mode — the clutter T21 removed from the default window is still
> reachable there. Assumption: show-all is R8's explicit face-value override, pinned by the pre-existing
> `show_all_never_reclassifies_anything_regardless_of_age`; the amendment is phrased over `W`, which `All`
> makes effectively unbounded, and bounding `All` as well would have *widened* the approved posture, which
> the contract forbids. Promotion trigger: show-all becoming routine, or a live observation of stale
> `unknown` tiles there being read as current activity. Source task: T21.

**Rejected:** the alternative of bounding `Window::All` too (a design preference, not a defect: it would
supersede R8's documented show-all semantics and exceed the approved amendment). Also rejected, per the
contract's own must-not-touch list: any second classifier or projection-local filter, harness-name
branching, absolute removal of `Unknown`, and re-opening T19's typed attestation rule.

## What changed (owns list)

| Path | Change |
|---|---|
| `crates/dashboard/src/shell/reclassify.rs` | The shared effective classifier. The `W` arm bounds the visible `Unknown` state; `close_stale_unknown` helper; module/function docs and the rollup invariant note |
| `crates/dashboard/src/json_stream/dto.rs` | Doc only — `from_observation` and `SessionState` now state the bound. No behaviour change |
| `crates/dashboard/src/shell/reclassify_tests.rs` | Boundary trio, outside-`W` idle case, cross-projection agreement, rewritten rollup uncertainty tests |
| `crates/dashboard/src/shell/reclassify_lease_tests.rs` | Observed-open fixture now expires into `Idle` at/outside `W` (was visible `Unknown`) |
| `crates/dashboard/src/opencode/mod_tests.rs` | Resync observation-only + unobservable cases updated; new five-class evidence table |
| `docs/specs/dashboard/visuals.md` | R6.7 note, R6.10 amended with the bound and a two-outcome scenario |
| `docs/specs/dashboard/layout.md` | "Unknown observation tiles": tile is window-bounded; past `W` it takes R5.2's idle treatment |
| `docs/specs/dashboard/client.md` | R1.7, R4 prose and the R4 scenario |
| `docs/specs/dashboard/overview.md` | R3.3 rollup paragraph + scenario, R3.4 observation/"cannot establish" bullets + scenario |
| `tasks/2026-09-18-agentgrid-json-state-stream.requirements.md` | R22/R28/R29 wording + a dated amendment paragraph |

Not in the list, deliberately untouched: `session_state/machine.rs`, `mosaic/view.rs`,
`json_stream/comparable.rs`'s mapping, the Claude adapter, the permission backstop, and the adapters'
evidence production. The TUI and JSON projections needed no change because both already consume
`reclassify`'s single result — that is the "one shared classifier" property, not an omission.

## Acceptance evidence

1. **One shared classifier; both projections agree.** `shell::reclassify` remains the only effective
   classification pass (`json_stream::comparable::build_snapshot_core` calls it exactly once and
   `dto::build_snapshot` only composes). `shell::reclassify::tests::both_projections_agree_on_the_bounded_unknown_state`
   reads one input back from all three consumer surfaces — inventory classification, layout entry, TUI
   tiled set — and asserts equal state, equal visibility (including `layout` carrying exactly the tiled
   states) and equal counts (`inventory.counts == layout.counts`, `running 1 / needs_you 0 / idle 2 /
   unknown 1`). *Evidence checked by the reviewer as its own conformance item.*
2. **Boundary at just-inside / at / just-outside `W`.**
   `unavailable_observation_is_unknown_just_inside_w_and_idle_at_and_outside_it` (classifier-level: the
   marker survives one millisecond inside; `Idle` + hidden + no tile at `W` and past it; counts move with
   it) and `observation_only_open_expires_into_idle_past_the_window_on_both_projections` (machine-derived
   observed-open turn, three frames: inside untouched as `Running`, at `W` and past `W` `Idle` on both
   projections, recorded activity time never refreshed). The bound is *strict* — at `W` is already outside —
   per acceptance 2; the pre-existing ordinary age demotion keeps R3.2's "more than `W`" boundary, and the
   two conventions are documented side by side at `cutoff_ms`.
3. **Every unattested evidence class.** `opencode::tests::every_unattested_evidence_class_is_unknown_inside_w_and_idle_outside`
   drives the real mapper/machine/resync path once per class — newest user message
   (`Succeeded([user])`), non-assistant newest (`Probed(NonAssistantMessage)`), empty history
   (`Succeeded([])`), failed probe (`Failed(Transport)`), unissued probe (`NotRequested`) — and asserts
   each publishes `ObservationStatus::Unavailable` and then, at each of inside/at/past `W`, the
   state/visibility/tile/count outcome on both projections (`unknown 1 → 0`, `idle 0 → 1`).
4. **Rollup and stale observation-only open.** `rollup_weakens_an_uncertain_child_to_unknown_at_the_parent`
   (fresh uncertain child → parent `Unknown`, both visible; the same child a window later → child `Idle`,
   parent `Idle`, nothing tiled) and `rollup_prefers_a_truthful_running_child_over_an_uncertain_one`
   (Running child wins; with only the fresh uncertain child the parent inherits `Unknown` — never
   `Running`). `unavailable_observation_outside_the_window_is_idle_and_promotes_nobody` covers the stale
   parent/child pair. The rollup invariant is untouched: nothing is strengthened into `Running`, and the
   pass needs no second bound because a child can only carry uncertainty inside `W` (argument recorded in
   the code comment at the rollup pass).
5. **Attested liveness regressions unchanged.** `running_with_current_liveness_is_not_age_demoted`,
   `event_attested_turn_stays_running_past_the_window_until_a_terminal_closes_it`,
   `untimed_active_wait_stays_needs_you_past_the_window_on_both_projections`,
   `lease_bound_active_wait_stays_visible_inside_its_lease_and_demotes_after_expiry` — all unmodified and
   passing, plus the `needs_you` bucket asserted `0` in the agreement test. They were green on the first
   run after the change, before any test edit, which is the strongest form of "unchanged".
6. **Specs and profile.** The five spec/requirements files above state the amended rule; no requirement
   still promises an unbounded visible `Unknown` (grep of `visuals.md`, `layout.md`, `client.md`,
   `overview.md` shows every `unknown` mention bound); `delivery-profile.md` already carries the approved
   amendment (untouched by this task) and `decisions.md` records the approval under an `APPROVAL:` heading.
   The requirements doc records the rule and *why* `schema_version` stays `3` (no field, type or value-set
   change; `visibility` keeps its non-`idle` definition) — a judgement call, stated rather than implied.
7. **Live corroboration** (read-only, authorized) — see the raw counts below.
8. **`make build && make test && make clippy && make fmt`** — clean, exit 0: 953 tests passed, 0 failed
   across the workspace (`dashboard` lib 798; integration `claude_ingress` 77 + 1 ignored,
   `claude_runtime` 20, `claude_adapter` 8, `json_stream_state_change` 2, `json_stream_shutdown` 3,
   `json_stream_failure` 3, `json_stream_cli` 2; `opencode_bridge` 29; `opencode_client` lib 11),
   `cargo clippy --all-targets -- -D warnings` clean, `cargo fmt --check` clean.

## Live corroboration — raw counts

Candidate build (this working tree, release), run read-only by the conductor's standing authorization:
`DASHBOARD_DISABLE_QUOTA=all ./target/release/agentgrid --json`, ~150 s, terminated with SIGTERM, exit 0
with a `shutdown` record as the last line (sequence 4). Ajeesh's own TUI was not touched and the installed
`~/.local/bin/agentgrid` was **not** reinstalled. Artifacts archived beside the "before" record as
`evidence/t21-stale-unknown-post-fix-capture.ndjson` and `…log` (deliberately left unstaged — the commit
policy for this task lists only the contract's owns list plus this report and `deferred.md`).

```
before (archived seq 6, evidence/window-2026-09-21-post-fix-capture.ndjson)
  inventory.counts {"projects":29,"sessions":500,"running":0,"needs_you":0,"idle":484,"unknown":16}
  layout.counts    {"projects":29,"sessions":129,"running":0,"needs_you":0,"idle":120,"unknown":9}

after  (candidate seq 3, evidence/t21-stale-unknown-post-fix-capture.ndjson)
  inventory.counts {"projects":29,"sessions":500,"running":0,"needs_you":0,"idle":500,"unknown":0}
  layout.counts    {"projects":29,"sessions":129,"running":0,"needs_you":0,"idle":129,"unknown":0}
```

- `layout.counts.unknown` **9 → 0**: the nine stale tiles are gone.
- `inventory.counts.unknown` **16 → 0**; the +16 move appears exactly once, in `idle` (484 → 500), and the
  129-session layout population moves the same way (idle 120 → 129).
- Every one of the 16 previously-`unknown` records is now `idle` with `visible: false`, and **none** of them
  appears in `layout.projects[].sessions` (`tiled_prior_unknown=0`). Of the 16, 9 were top-level (the nine
  tiles) and 7 were subagents: Tyr, Hades, Handel-7, Heimdall, Voldemort-3, Chopin, Joker, Trinity,
  Pazhassi-2 were the tiles, all now `idle`.
- `running` and `needs_you` are **unchanged** at `0`/`0` in both captures, on both populations — no
  attested liveness was demoted, which is also why the environment shows no positive control here.
- The reviewer reproduced this independently: it derived the same 16 prior-`unknown` ids from the archived
  capture, matched all 16 to `idle, false` in the candidate capture, and quoted the same counts.

## Judgement calls recorded, not hidden

- **Strict vs. inclusive `W` boundary.** Acceptance 2 fixes the uncertainty bound as strictly inside `W`
  (`Unknown` just inside, `Idle` at `W` and beyond), while R3.2's ordinary age demotion keeps its historical
  "more than `W`" boundary and its existing test. Both are stated at the comparison site in `reclassify.rs`.
- **`Idle` decisions use R3.3's effective last update** (newer of a session's own activity and its freshest
  child's), so a live child keeps its parent on screen and the effective age, not the raw age, decides
  "outside `W`". This is what makes "no session renders `Unknown` outside `W`" true under R3.3 rather than
  in tension with it.
- **`Window::All` is unchanged** — see the deferred entry above.
- **`schema_version` stays 3** — reasoned in the requirements amendment (no breaking field/type/value-set
  change); flagged here because it is a judgement, not a mechanical consequence.

## Pre-existing flake observed during validation (not caused by this task)

The first `make test` failed one integration test,
`json_stream_state_change::idling_through_a_wake_interval_with_no_change_emits_no_second_line`, which
spawns the real built binary against Ajeesh's live opencode2 server and requires five seconds of perfect
quiescence after a three-second settle. A/B evidence: on the **unmodified base commit** `2fb5f5f` (separate
`git worktree`, same test) it failed run 1 and passed run 2; on this candidate it passed both runs; the
re-run of `make test` passed it too. Cause is environmental — the live server exposes ~500 sessions, and
the startup resync emits snapshots in batches well past the test's settle window (`target/debug/agentgrid
--json` observation: `0 → 28 → 435 → 500` sessions across four emissions). This is the same file the run
already flags as historically flaky (`evidence/m6-preexisting-json-stream-failures.md`), where the recorded
symptom was a different one (a SIGINT/shutdown race). No code change was made for it.

## Provenance

Candidate is uncommitted working-tree state on `main` at `2fb5f5f`, staged and committed as this task's
commit (contract owns list + this report + `deferred.md` only; the unrelated in-flight changes to
`docs/specs/CLAUDE.md`, `docs/specs/README.md`, `PLAN.md`, `decisions.md` and the untracked omp-harness
files in the tree are **not** staged).
