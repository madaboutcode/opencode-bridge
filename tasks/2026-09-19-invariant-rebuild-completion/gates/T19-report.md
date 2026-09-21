# T19 — gate report (v4)

**Provenance:** this report gates the fix-forward commit on top of `9feda68`, which carried T19 v2's
gate. v2's gate report is preserved in history at `9feda68`; this file supersedes it as the task's
gate, and covers the whole v3/v4 candidate.

**Conformance:** **yes** — the reviewer's explicit pass-2 verdict: *"Conformance verdict against
sealed v4: YES. Defect findings: none above the depth line."*
**Calibration:** delivery profile **v1** · contract / Review Frame **v4**.
**Passes:** 2 (both fresh against the amended contract; the v1/v2 passes earned no credit, by the
contract's own rule).

- **Pass 1** (fresh, complete v3 candidate → reviewed against v4) — three HIGH findings, all resolved
  in-loop:
  1. *Rule 3 not implemented* — the rollup still promoted `Running` from a child's structural turn
     and had no uncertainty rollup, no parent-attention precedence. Fixed: `child_rollup` +
     `ChildRollup::merge` + the attested-only promotion pass, with the five acceptance-14 directions
     pinned on both projections.
  2. *The live proof was not extended for v4* — no proof that the 5 promoted parents were not
     re-upgraded, and no per-relationship assertions. Fixed: the v4 extension in
     `evidence/T19-v3-cold-start-proof.md` (per record **and** per parent/child edge).
  3. *The mapper CONTRACT did not enumerate Rule 1's cases individually*. Fixed: a CONTRACT
     GUARANTEES bullet naming all five (unfinished-assistant, user-newest, absent/empty, failed,
     fetch-control `NotRequested`).
- **Pass 2** (verification + fresh scan of the frozen candidate) — no residual findings; the
  reviewer's follow-up scan: *"Rule 3 implementation now present and tests cover all five
  directions/both projections; mapper CONTRACT taxonomy bullet now satisfies acceptance 15; v4
  evidence extension has per-record + 366 edge/per-parent assertions. No remaining defect found."*

**Residuals:** none.
**Challenges:** none outstanding. v1's escalation (the `NeedsYou`-masking gap) and v3's escalation
(historical sessions rendering `running`) are both closed by the successive amendments and recorded
in `escalation-T19.md` / `escalation-T19-old-sessions-running.md`.
**Contested:** none.

**Deferred:** the `Failed`-tool wait — recorded, not fixed, in `deferred.md` (carried from the v2
commit): scenario — a correlated tool finishes `Failed` while the wait and/or turn persist
(`machine.rs:1249` clears only on `Succeeded`); consequence — a possibly stale `NeedsYou` can
remain; assumption — failure does not prove the human request resolved; promotion trigger — spec or
harness evidence that failure terminates the request, or a live stale-permission observation; must
be called out at Milestone 6. **Source task:** T19.

---

## What this commit changes

**Rule 1 — source truth.** `crates/opencode-client/src/opencode.rs`: `latest_message_finished`'s
boolean collapse is replaced by `LatestTurnEvidence` (`UnfinishedAssistant` / `FinishedAssistant` /
`NonAssistantMessage` / `Absent`) and `latest_turn_evidence` — a pure wire reading, no policy. The
name `NonAssistantMessage` is deliberate: a live probe found a `compaction` newest message, which
asserts no more than an unanswered user message does. `opencode/mapper.rs`: `MessageFetch` gains
`Probed(LatestTurnEvidence)`, `NotRequested` is redefined as a pure fetch-control outcome,
`is_running` is deleted, and `observation_kind` returns an explicit outcome per case (only
unfinished-assistant work attests `OpenNow`; terminal assistant closes; everything else is the
per-session unavailable outcome). `opencode/mod.rs`: both probe/fetch gates carry the probe's own
reading through instead of collapsing it to "probably open".

**Rule 2 — provenance and expiry.** `snapshot.rs`: `OpenAuthority` (`EventAttested` / `Observed`)
carried on the existing `LivenessBasis` with an accessor; the struct was re-measured at 32 bytes
(unchanged, the new byte fits the existing padding). `session_state/machine.rs`: `liveness_basis()`
derives the authority from the turn's own basis kind — never from harness identity — and carries
none for an idle basis. `shell/reclassify.rs`: the `W` arm exempts only a **currently attested**
open: `EventAttested` keeps the adapter's own liveness judgment as the bound; `Observed` is current
only while its own evidence (`last_updated`) is inside `W`, and past that the session becomes the
**visible `Unknown`** state — never a silent `Running`, never a hidden `Idle`.

**Rule 3 — attestation-aware rollup.** `shell/reclassify.rs`'s R6 promotion stage now consumes each
child's post-attestation effective classification: half `ChildRollup::Running` only from a child that
is `Current` **and** `Running`; a child's uncertainty rolls up as the parent's visible `Unknown` only
where the parent's own attention is `Idle` (a demotion result) — never over a parent's own
`Running`/`NeedsYou`/`Stale`; and `ChildRollup::merge` is where the invariant lives: *aggregation may
preserve or weaken a child's certainty, never strengthen `Unknown` into `Running`*.

## Criterion evidence

| Criterion | Evidence |
|---|---|
| Behav. 1 / acc. 1 — lane gone, no synthetic publication | Lane deleted in v2; `opencode_publishes_nothing_on_the_clock_across_two_heartbeat_intervals` drives the adapter's remaining timer lanes across two former intervals on a **virtual** clock (`start_paused` + `time::advance`) with both eligible populations, asserting silence, unchanged badges and unchanged `activity_revision`, with the permission lane's REST passes counted so the silence cannot pass vacuously. |
| Behav. 2 / acc. 2, 4 — invariant, active waits, timed directions | `untimed_active_wait_stays_needs_you_past_the_window_on_both_projections`, `lease_bound_active_wait_stays_visible_inside_its_lease_and_demotes_after_expiry`, `running_with_current_liveness_is_not_age_demoted`, `claude_lease_expiry_still_demotes_under_the_new_w_arm_rule`. |
| Behav. 3, 4 — closed verdicts, no false positive | `closed_verdict_needs_you_demotes_past_the_window_on_both_projections`, `closed_verdict_needs_you_carries_a_non_live_basis`, `open_turn_survives_the_window_while_a_quiet_session_still_demotes_on_both_projections`, `session_older_than_window_becomes_idle`. |
| Behav. 5, 6 — no fabricated freshness | The observations still carry source activity time (T18's tests untouched); reclassify is a pure projection pass; the clock test asserts `activity_revision` unchanged. |
| Behav. 7 / acc. 6 — resync outcomes | `resync_says_open_stays_visible_and_expires_into_unknown` (open, and its Rule 2 expiry), `resync_says_closed_demotes_and_is_not_visible`, `resync_unobservable_turn_is_unknown_and_never_gone` — each names the fact it rests on in code. |
| Behav. 8 / acc. 7 — Claude | Nothing observable changes: a lease-expired badge is demoted by the lease pass before `W` (pinned), and a lease-valid open turn was already exempt because Claude's own heartbeat lane republishes it (its existing test still passes). The `W`-arm expiry is a no-op for a lease-governed badge inside its lease. |
| Behav. 9 — the T17 inventory | Below. |
| Behav. 10 — the `Failed` wait | `deferred.md`, recorded not fixed; `machine.rs:1249` untouched. |
| Behav. 12 / acc. 12 — Rule 1 taxonomy | `latest_turn_evidence_*` (client, per case, including a live-observed `compaction` kind) and `rest_turn_decision_taxonomy_never_assumes_openness` (mapper): unfinished-assistant → open; user-newest → unavailable **at any age, however fresh**; absent/empty → unavailable; failed probe → unavailable; `NotRequested` → unavailable; terminal assistant → closed. Positive control: `detail_reports_open_for_unfinished_assistant_evidence` plus the live server's own cross-check (below). |
| Behav. 13 / acc. 13 — Rule 2 | `observation_only_open_becomes_visible_unknown_past_the_window_on_both_projections` (inside `W` untouched; past `W` visible `Unknown` on both, never `Idle`-hidden, never `Running`) and `event_attested_turn_stays_running_past_the_window_until_a_terminal_closes_it`. |
| Behav. 15 / acc. 14 — Rule 3 | `rollup_promotes_running_from_a_currently_running_child` (event-attested **and** freshly observed), `rollup_weakens_a_stale_observation_only_child_to_unknown_at_the_parent`, `rollup_prefers_a_truthful_running_child_over_an_uncertain_one` (mixed, both orders), `rollup_does_not_overwrite_a_parents_own_current_attention`, `rollup_promotes_nothing_from_closed_or_idle_children` — each on both projections. |
| Behav. 16 / acc. 8 — JSON wire shape | No field added, no `SCHEMA_VERSION` change (still 3, seen in the live capture); the R47 agreement test still passes; both projections agree in every new test. |
| Acc. 11, 15 — live proof | `evidence/T19-v3-cold-start-proof.md`, both captures. |
| Behav. 11 / acc. 10 | `make build` clean · `make test` exits 0 · `make clippy` clean (`-D warnings`) · `make fmt` clean. Dashboard lib **829 passed / 0 failed**; 13 suites green workspace-wide. |

### Behaviour 9 — current-caller inventory (T17's prerequisite)

After this change **no OpenCode runtime caller** of `PublicationShell::heartbeat_tick` /
`heartbeat_tick_with` / the scheduler / its corrective publication remains. Remaining callers are the
**Claude lane only**: `claude/mod.rs:455` (interval) → `:536` (arm) → `claude/mapper.rs:1061`
(`heartbeat_tick`) → `publication.rs:1079`. Non-runtime mentions: the scheduler's own tests
(`session_state/publication_tests.rs`, `dismissal_regression_tests.rs`), the Claude mapper/adapter
tests, and `logging/mod.rs`'s `log_heartbeat_republish` doc (still serving that lane). OpenCode's only
remaining `HEARTBEAT_INTERVAL` use is as a duration inside a T19 test.

### Live proof (acceptance 11 and 15), read-only against Ajeesh's server

Pre-fix contrast (recorded, cited): 500 sessions, **16 `running` and visible**, ages 1.7–12.7 d, 9
rendered rows.

| Capture | inventory | layout |
|---|---|---|
| v3 rules (Rules 1–2) | 500 · running **0** · idle 489 · unknown 11 | 129 · running **0** · idle 125 · unknown 4 |
| v4 (Rules 1–3) | 500 · running **0** · idle 484 · unknown 16 | 129 · running **0** · idle 120 · unknown 9 |

Per record: no admitted record is `running` in **any** snapshot of either run; every record older
than `W` (900 s) is not `running`; every `unknown` is `visible`; no `idle` is visible; max age
≈ 14.6 d; **no** record inside `W` (so the live server supplied no positive control — said
explicitly, with the unit tests named instead, as T18 did).

Per relationship (v4): **366** parent/child edges, **0** with a `running` side; **0** of the 57
parents present is `running`; the **5** parents that rolled uncertainty up are listed individually
with the children they inherited it from and each parent's **own** newest message
(`assistant` terminal in all five), so every rollup is the child's uncertainty and never an upgraded
`Running`; the 11 seed children are all visible `unknown`. The 16 non-`idle` rows are exactly the
escalation's 16.

Server-side cross-check (read-only, `opencode2 pair` + the dashboard's own endpoints):
`GET /api/session?limit=500` → **500**, matching the admitted set; the newest-message probe of every
non-`idle` record classifies as user / absent / `compaction` (Rule 1) or unfinished-assistant with
weeks-old evidence (Rule 2). **No writes to the server**; the only Claude-side lanes are the
listen-only hook socket, the `kill(pid, 0)` probe (all cells `RECORDED_ONLY`, the two
attention-bearing blocking cells 0), and **no live Claude process was started, signalled or killed**.

### Spec sync — every line touched, and everything deliberately left

Touched in this commit: `overview.md` R3 (the exception is qualified as "currently attested" in
R3.4's terms) and R3.4 (the exception now lasts only while attested, with the event-attested versus
observed distinction, the visible-unknown outcome, and a scenario covering all three directions);
`client.md` R4 (a new paragraph stating what a REST response may assert, the five cases, the
observation-open expiry, and the event-attested exception, plus a scenario) and R1.7 (the open-turn
exception qualified the same way).

Deliberately left, with reasons: `client.md` R1.3 (reviewed — still accurate: its "may be published
because…" list is a possibility list, and an unavailable-marker change is a lifecycle-state change,
so the revision clause still holds); `client.md` R1.3 `:164-166`/`:194-197`, R1.7 `:328-329`, `:346`,
`:421-422` (heartbeat mechanics and the lease that still exist for the Claude lane, scoped in v2 and
untouched by v3/v4 — T17 owns their final sync); `visuals.md` R6.9 (describes the lease-expiry
`stale` badge; the change leaves it alone — an OpenCode badge never reaches `Stale`); `claude.md`
(Claude's adapter and lease are untouched by v3/v4).

### Disclosures

- **The divergence checker's probe classifier** was renamed `checker_probe_turn` and re-documented;
  its verdicts are unchanged. This is the one place outside the two named gates that v3 required me
  to touch, because it referenced the deleted client function and was documented as sharing the
  mapper's old default-true bias. It decides no turn and attests nothing to `session_state`; T14
  owns the checker's deletion.
- **`Window::All` and the Rule 2 expiry:** `Window::All` carries no numeric `W` to compare an
  observation's evidence against, so the expiry runs in the windowed arm only. Under `a` the user has
  explicitly asked to see everything, and nothing is demoted there — the same carve-out the lease
  pass has always had. Recorded rather than silently widened.
- **The `Unknown` rollup makes some previously hidden rows visible.** The 5 rolled-up parents show as
  visible `unknown` where the pre-T19 build hid them as `idle`; that is Rule 3's ruled outcome
  ("at most `Unknown`", visible rather than hidden) and the live proof reports the exact rows.
- **Mechanical migrations outside the enumerated owns list** (all forced by the model/semantics
  change, each with an inline comment): `json_stream/dto.rs` (fixture basis gains an authority),
  and the v2-era migrations already committed at `9feda68`. No production line in
  `json_stream/change_detect.rs` was touched in this commit (its two v2 fixture edits are in `9feda68`
  and justified line by line in that commit's report), and `SCHEMA_VERSION` is unchanged.
