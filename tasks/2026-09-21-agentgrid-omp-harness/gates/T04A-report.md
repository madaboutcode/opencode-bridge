# T04A — gate report

**Conformance:** yes — the definitive reviewer (`luna-high`, reviewer-reported route `openai-codex/gpt-5.6-luna:xhigh`, user decision RV-1) returned **YES**: "conformant to T04A contract v2 and delivery profile v1. I found no supported-path defect and no release-profile Correct-now issue." The substitute reviewer (`mimo-pro`) that ran the loop while the luna route was quota-blocked had also returned **YES** at both of its passes.
**Calibration:** delivery profile version 1 · contract version 2 · Review Frame version 2 ("As of: contract version 2")
**Passes:** the substitute loop used its full budget of 2 passes (2 MINOR + 2 LOW findings at pass 1, all closed); the definitive `luna-high` review was one fresh full pass over the committed revision, with no finding to repair
**Residuals:** none
**Challenges:** three challenges to the seam's contract-mandated behavior, raised by the substitute reviewer and independently re-assessed by `luna-high` — all three stand as contract-shape tensions rather than implementation defects, each with a reopen trigger
**Contested:** none unresolved

## Reviewer identity and binding

| | |
|---|---|
| Reviewer used (definitive) | `T4AImplementer.T04AReviewerLunaHigh`, registered agent `luna-high`; its own runtime report: route `openai-codex/gpt-5.6-luna:xhigh`, model `openai-codex/gpt-5.6-luna`, reasoning effort `xhigh` (user decision RV-1) |
| Reviewer used (substitute loop) | `T4AImplementer.T04AReviewer2` (`mimo-pro`), one instance for both passes, while the luna route was quota-blocked |
| Reviewer originally bound | `luna-high` (`T4AImplementer.T04AReviewer`, agent `luna`), spawned before coding as the contract requires |
| Binding history | the originally bound instance failed twice before reading any file with `[openai-codex-2/gpt-5.6-luna] Codex error event: The usage limit has been reached (code=usage_limit_reached)`; a fresh alias-bound retry failed identically; `mimo-pro` then ran the loop as a documented substitute (`decisions.md`'s agent-role clause covers a binding that cannot execute its role); after the provider was restored, a fresh instance bound to the raw selector `openai-codex/gpt-5.6-luna:xhigh` was rejected at preflight (`Unknown agent "openai-codex/gpt-5.6-luna:xhigh"` — the spawn interface takes registered agent names only); user decision RV-1 then launched the registered `luna-high` agent, which reported route `openai-codex/gpt-5.6-luna:xhigh`/`xhigh` and completed the definitive review. `Main` directed and was notified at every step. |
| Implementer | `T4AImplementer` — `deepseek-flash` (distinct instance; never the reviewer) |
| Spawn timing | a reviewer was spawned before implementation and replied exactly `READY FOR REVIEW`, carrying no finding; the definitive `luna-high` review was a fresh instance over the committed revision |
| Lens | `code-quality`, `writing-unit-tests` — read and applied by every reviewer |
| Calibration given at spawn | the contract path plus the delivery-profile path it names, and nothing else — no re-inlined text, no suspected defect, no checklist; the prior gate report was named as history to verify independently rather than to ratify |
| Workspace | `/Users/ajeesh/Library/Application Support/workspace-manager/79671c27-omp-t4a`, branch `omp-t4a`; the source checkout was never edited |

## Deliverable

One provider-neutral canonical event and its reducer arm, in the owned existing files:

| File | Change |
|---|---|
| `crates/dashboard/src/session_state/events.rs` | `CheckpointToolObservation` + `SessionCheckpointObservation` (the sealed field partition), the `CanonicalEventKind::SessionCheckpointObserved` variant, one explicit `freshness_at` arm (receipt instant for this variant only), CONTRACT/EXPECTS/FAILURE text |
| `crates/dashboard/src/session_state/machine.rs` | one `reduce` arm, `on_checkpoint_observed`, two private assertion helpers, `MAX_CHECKPOINT_TEXT_CHARS`, CONTRACT/EXPECTS/FAILURE text |
| `crates/dashboard/src/session_state/events_tests.rs` | variant freshness proof |
| `crates/dashboard/src/session_state/machine_tests.rs` | the seam's behavioral proof (11 tests) |
| `crates/dashboard/src/session_state/publication_tests.rs` | unchanged-handoff proof (1 test) |

Behavior: one accepted checkpoint replaces every fact it owns — the turn fact, the title, the last prompt, the final text, `model`, `usage`, `open_tools`, `recent_actions` — in a single `apply` call, clears `files_touched`, and touches nothing else. It is always one semantic change, so `apply` advances `activity_revision` once, renews an open turn's lease, and publishes exactly one `Snapshot`, even when every carried fact already matched; its freshness is the envelope's receipt instant. `Keep`/`NoTurnFact` in an owned slot, a repeated admitted open-tool fact, and a carried string past the shared 500-character capacity are asserted before any stored fact is touched; a 65th open tool is refused with the existing `OpenToolLimitExceeded` diagnostic without evicting an admitted tool; a closed turn holds no tools (the core's own containment) and earns no capacity diagnostic. No new file, no new module, no publication API or type change, and no adapter, spec, or omp file was touched.

## Review Frame check

The frame supplied with contract version 2 ("As of: contract version 2") was read by the reviewer at spawn and applied as disposition/budget calibration, never as discovery scope. No finding was suppressed by it and no profile clause was rejected. The reviewer raised three explicit challenges to contract-mandated behavior (below) and recorded them rather than erasing them; it also recorded that no finding reaches the profile's "Correct now" class — no fabricated attention/identity, no state corruption, no cross-session leak, no wire data retained, no capacity amplification, and no regression to existing adapter behavior (the diff is purely additive). The definitive `luna-high` pass, reading the contract and the committed source from scratch, independently recorded the same class: "No finding reaches Correct now."

## Evidence

Scoped runs, all inside the isolated workspace (never project-wide):

- `cargo test --lib -p dashboard checkpoint` → 18 passed, 0 failed (the whole seam: machine, events, publication).
- `cargo test --lib -p dashboard session_state` → 118 passed, 0 failed.
- `cargo test --lib -p dashboard` → 816 passed, 0 failed (the crate hosting the change, run to prove no existing adapter or shared-core behavior moved).
- `cargo clippy -p dashboard --all-targets` → clean (zero warnings, zero errors) after every revision.
- The reviewer independently re-ran `cargo test -p dashboard --lib checkpoint` → 16/16 at pass 1 and 18/18 after the fixes, and independently checked that the diff is additive-only (no pre-existing arm or line drifted) and that the delivery boundary held (`registry.rs`, `publication.rs`, `mod.rs` production code, and every adapter/spec/omp file untouched).
- The definitive `luna-high` reviewer ran `cargo test --lib -p dashboard checkpoint` → 18 passed, 0 failed and `cargo test --lib -p dashboard session_state` → 120 passed, 0 failed in the isolated workspace, and explicitly did not run project-wide build/test/lint/format or rely on the substitute's broader commands.

Acceptance-evidence coverage, one clause at a time:

| Contract acceptance clause | Test |
|---|---|
| exact field replacement in one transition | `checkpoint_replaces_every_owned_fact_atomically` |
| empty tool/action collections clear stale values | `checkpoint_empty_tools_and_actions_clear_stale_ones` |
| absent prompt/text (and model/usage/title) clear | `checkpoint_clear_slots_clear_stored_facts` |
| resolved title set/clear through the one owned title slot | `checkpoint_resolved_title_wins_the_single_owned_title_slot` |
| invalid owned-field `Keep` rejected | `checkpoint_keep_in_owned_slot_is_asserted` |
| `NoTurnFact` turn rejected | `checkpoint_no_turn_fact_is_asserted` |
| over-capacity carried string rejected, not truncated | `checkpoint_over_capacity_string_is_asserted` |
| 500-character bound held without amplification | `checkpoint_carried_strings_stay_within_the_shared_text_capacity` |
| unchanged checkpoint advances activity/freshness and emits one Snapshot | `unchanged_checkpoint_advances_activity_and_freshness_and_publishes_once` |
| file facts clear while identity/attention/unrelated state remains | `checkpoint_clears_files_and_preserves_unrelated_state` |
| checkpoint's own turn verdict, no synthesized badge | `checkpoint_closed_turn_publishes_the_checkpoints_own_verdict` |
| closed turn holds no carried tools, no capacity diagnostic | `checkpoint_closed_turn_drops_carried_tools_without_a_capacity_diagnostic` |
| first-observed-open basis, epoch established, older event still fenced | `checkpoint_first_observed_turn_is_not_an_attested_event_start` |
| 65th open tool refused without eviction | `checkpoint_beyond_open_tool_capacity_refuses_excess_without_eviction` |
| 17th action drops the oldest | `checkpoint_retains_only_the_newest_sixteen_actions` |
| repeated open-tool fact rejected | `checkpoint_duplicate_tool_fact_is_asserted` |
| wire/source time cannot control freshness | `checkpoint_freshness_is_the_receipt_instant_and_not_any_carried_time` |
| existing shell sink failure/retry applies this event once | `failed_checkpoint_enqueue_retries_without_reapplying_the_checkpoint` |

## Findings and dispositions

### Pass 1 — verdict **YES** (conformant to contract v2 and the implementation gate); two MINOR and two LOW findings, none blocking

1. **MINOR — the `NoTurnFact` panic fired after partial mutation**, contradicting the reducer's own "asserted before any mutation" claim, so the seam's "no intermediate state is ever observable" promise held only under fatal-panic semantics. **Disposition: correct now.** The check is now the last assertion in the up-front block, before any stored fact is touched; the match arm is `unreachable!("asserted before any mutation: a checkpoint always carries its turn")`, and the `#[should_panic]` test still covers the rejection.
2. **MINOR — two contradictory mapper-bug input shapes were silently resolved rather than asserted**: (a) duplicate `ToolId`s in `open_tools` resolved last-wins, silently discarding the earlier entry's carried start/action facts, and at the 64 boundary a duplicate even earned a spurious `OpenToolLimitExceeded` for a non-excess entry; (b) a `ClosedNow` turn carrying `open_tools` capacity-diagnosed them and then dropped them silently. **Disposition: (a) correct now, (b) partially accepted — see the contested record below.** (a) is now an assertion reached before any capacity logic (`checkpoint_duplicate_tool_fact_is_asserted`). For (b) no assertion was added, because a closed turn with a still-active tool is legitimate fold input that the machine's own containment already defines; what was fixed is the diagnosed wart — every carried tool fact is still validated, then a closed turn drops the admitted set and any capacity diagnostic wholesale (`checkpoint_closed_turn_drops_carried_tools_without_a_capacity_diagnostic`), stated in the reducer comment and the module FAILURE BEHAVIOR text.
3. **LOW — the `ClosedNow` attention→verdict mapping was untested** (an "always `None`" bug would have passed the whole suite). **Disposition: correct now.** The test now asserts a carried `NeedsKind` reaches both the published badge and the stored phase verdict, and that a later checkpoint's own verdict replaces it, including to `None`.
4. **LOW — `SessionCheckpointObservation`/`CheckpointToolObservation` are missing from `session_state::mod.rs`'s `pub use` surface** while every sibling events type is re-exported there, leaving the canonical vocabulary surface inconsistent. **Disposition: skipped — recorded as a follow-up, with a boundary disagreement recorded below.** Nothing is blocked: both types are reachable through the public `session_state::events` module, and no test, adapter, or mapper currently imports them from the module root. The exact fix for whoever owns that surface is one line: add both names to `mod.rs`'s `pub use events::{…}` list. The reviewer accepted the skip at pass 2, and the definitive `luna-high` review independently classified it the same way: "a below-depth observation … outside the sealed T04A owns list and no current caller requires the root path, so I did not classify this as a T04A finding or Correct-now issue."

### Pass 2 — verdict **YES**, no residual, no new finding above the line

The reviewer verified findings 1–4 landed, ran one fresh scan of the changed areas, and re-ran the focused suite (18/18). It accepted the finding-2(b) disposition explicitly ("I accept your disposition — no contestation; the drop is the machine's own containment (`on_turn_ended` precedent) and `omp.md` R19 carries per-tool facts independent of the turn fact, so closed-turn-with-tools is legitimate fold input and asserting it would panic on truth"), and accepted the finding-4 skip. It raised no profile challenge and no Review Frame challenge beyond A–C, and reported no contestation.

### Definitive review — `luna-high` (user decision RV-1), verdict **YES**

One fresh full pass over the committed revision `bed1fe6`, with the contract, profile, both skills, the committed gate report as history, and the full source and diff in hand; it was asked for its own verdict rather than ratification. It reported **"YES — conformant to T04A contract v2 and delivery profile v1. I found no supported-path defect and no release-profile Correct-now issue."** with **zero findings**, so no repair pass and no pass-3 request arose.

Its evidence, in its own categories: the variant and field partition are exactly the sealed shape with one dispatch arm and one reducer and no production publication API change; the reducer validates owned `Set`/`Clear` fields and bounded strings before stored-fact replacement, replaces title/prompt/final text/model/usage/tools/actions, clears `files_touched`, preserves unrelated state, restores ordinary tools with their carried `started_at`/`action`, retains the newest 16 actions, refuses excess tools with the existing diagnostic, and always returns `semantic_change = true` for one `Snapshot`; `freshness_at` has a variant-only arm returning the envelope `observed_at` with every existing source-timestamp/`None` arm untouched; the publication retry test exercises the existing apply-and-publish pending path; and the commit diff is additive to the five owned session-state files plus this report, with no adapter, registry, publication-production, spec, or omp change.

It ran `cargo test --lib -p dashboard checkpoint` → 18 passed, 0 failed and `cargo test --lib -p dashboard session_state` → 120 passed, 0 failed, and explicitly did not run project-wide build/test/lint/format or lean on the substitute report's broader commands. Its independently reported runtime: registered reviewer `luna-high`, route `openai-codex/gpt-5.6-luna:xhigh`, model `openai-codex/gpt-5.6-luna`, reasoning effort `xhigh`.

It re-assessed the three preserved challenges independently — each "stands as a … tension, not an implementation defect" — and classified the missing `mod.rs` re-export as a below-depth observation outside the sealed T04A owns list with no current caller requiring the root path. Its profile class: "No finding reaches Correct now."

One new LOW observation from the substitute's pass 2, non-blocking and left to my option: **the repeated-tool-id assertion is admission-dependent** — in a list longer than the capacity where *both* occurrences of an id fall past `MAX_OPEN_TOOLS_PER_SESSION` (e.g. `[c0…c63, x, x]`), neither occurrence is admitted, so the repetition escapes the assertion, slightly overstating the FAILURE BEHAVIOR text's uniformity claim. **Disposition: correct now as a documentation-accuracy fix, not a semantic change.** Nothing is silently resolved in that case (the whole excess tail is refused in order, deterministically, and nothing in it is retained), so the behavior was already right and only the wording overstated it. The FAILURE BEHAVIOR text now says "the same *admitted* open tool" and states the excess-tail rule explicitly. This edit landed after the substitute's pass 2 and before the definitive review — it is comment/text only, no executable line changed — and the definitive `luna-high` pass read that final text; the focused suite and clippy were re-run clean after it.

## Import, structure, and behavior checks

- **Imports/dependencies** — no manifest change and no new crate dependency. `machine.rs` imports two types from its own sibling module; the test files use the existing `use super::*` surface.
- **Structure** — one variant, one arm, one reducer, two assertion helpers, one constant. No new file, no new module, no second session model, no batch/Vec checkpoint API, no publication API change. `session_state::events` remains the sole canonical vocabulary and `machine.rs` its sole reducer.
- **Behavior** — `cargo test --lib -p dashboard` passes 816/816, including every pre-existing Claude, OpenCode, registry, publication, shell, and mosaic test, so no existing adapter's behavior moved. The only new `freshness_at` arm is the new variant's; every existing arm's expression is unchanged, and `events_tests.rs` still proves the `None`-and-source-time behavior of the variants that had it. The reviewer confirmed the diff is additive-only.
- **Boundary** — `git status --porcelain` for the implementation lists exactly the five owned session-state files; the other modified/untracked workspace paths (spec index edits, `PLAN.md` gate-log rows, `docs/specs/dashboard/omp.md`, the T01 report, two spike scripts) are copied run dirt that predates this task — the reviewer independently attributed them by mtime and content and confirmed they are not this task's writes.

## Deferred, skipped, residual, and contested

- **Deferred** — none. `deferred.md` is unchanged and therefore not part of this commit: no finding was credible-but-out-of-scale against the supported workflows and release bar, which the delivery profile requires before an entry may be appended. The three challenges below are contract-shape observations with reopen triggers, not deferrable release findings.
- **Skipped below the depth line** — reviewer finding 4 (the `mod.rs` re-export), recorded with its one-line follow-up; the reviewer accepted the skip (low severity, types reachable via `pub mod events`).
- **Residual above the line** — none.
- **Profile challenges** — none.
- **Boundary disagreement (recorded, both readings)** — the reviewer's factual correction to my finding-4 rationale: it reads the delivery boundary as "only existing files in `crates/dashboard/src/session_state/`", which would put `mod.rs` in-boundary; I read the sealed text's explicit owns list plus the commit restriction (`commit only the contract owns list`) as excluding it. The skip stands as an accepted, low-severity follow-up either way, and no file outside the five owned ones is committed.
- **Review Frame challenges (three, preserved verbatim in substance)** —
  1. **A — `active_human_wait` preservation conflicts with the machine's own one-wait invariant rationale**: `apply_observed_turn` deliberately clears the wait on turn closure ("a correlated wait pointing at a tool this just dropped can never be satisfied again, and `attention()` checks `active_human_wait` before `phase`, so a survivor would permanently mask this session behind `NeedsYou`"), yet a closed-turn checkpoint drops every open tool and preserves the wait — the new test even asserts the `NeedsYou` mask. The reviewer's finding: this is exactly what contract v2 mandates, so the implementation is conformant, and the sealed contract itself re-opens the masking condition. Reachability: unreachable today — R22.2 drops approval records and emits no needs-you badge from omp, checkpoint tools are forced ordinary, and no existing adapter constructs this variant. Reviewer disposition: record for this run; reopen trigger: any future mapper that can create an active human wait and also emits `SessionCheckpointObserved`, or a real omp session observed with a surviving wait after a closed-turn checkpoint. **Implementer disposition: contract-mandated, unchanged** — the unrelated-state clause is explicit and the checkpoint carries no wait fact. **Definitive `luna-high` re-assessment:** the challenge "stands as a contract-shape tension, not an implementation defect … explicitly required by v2's unrelated-state preservation"; its reopen trigger is "if a later contract authorizes checkpoint-owned wait clearing, or the omp protocol gains a trustworthy live attention/approval record that makes this path reachable and requires different precedence."
  2. **B — `current_action` preservation versus `omp.md` R22's tile-current-action semantics after restore**: the contract's "all and only checkpoint-owned facts" plus "any state not carried by the event" mandate preserving `current_action` (R22's checkpoint fact list has no current-action entry); the consequence the reviewer records is that after an agentgrid restart the machine is new (`current_action: None`), so a checkpoint-restored session shows no current-action headline even though the restored open tools carry action facts, and on reconnect the preserved line may be older than the newest restored tool's action. Reviewer finding: not fabrication and not state corruption — a fold-completeness nuance the sealed skeleton fixed. Reviewer disposition: record for this run; reopen trigger: T05 integration or tile-rendering review finds the restored tile must show the newest restored tool's action line — then the fix belongs in T05 mapping or spec reconciliation, and this seam's owned partition would need contract revision first. **Implementer disposition: contract-mandated, unchanged, disclosed for the caller** — the partition carries no current-action fact, `SessionSnapshot::recent_actions` is documented as "never including the current value of `current_action`" (so a reducer-side derivation would have to split the carried ring to keep that invariant), and the action facts the checkpoint does restore land in `recent_actions`, which is asserted. The reviewer accepted this reasoning at pass 2. **Definitive `luna-high` re-assessment:** the challenge "stands as a contract/product tension, not an implementation defect: `current_action` is not carried and is deliberately preserved rather than synthesized from `open_tools`"; its reopen trigger is "if `current_action` becomes checkpoint-owned or R22/T05 makes restored current-action display an explicit acceptance requirement."
  3. **C — title precedence is a reducer-defined rule the sealed text leaves open**: `descriptor.wire_title` and `title` both target the one `wire_title` slot; the contract says both "replace their corresponding facts" but names no precedence. The implementation applies the descriptor fact first and the mapper-resolved `title` last, pinned by `checkpoint_resolved_title_wins_the_single_owned_title_slot`. Reviewer disposition: note only — deterministic, documented, and consistent with the documented mapper resolution order; no change required. **Definitive `luna-high` re-assessment:** the challenge "stands as an underspecified precedence rule, not a defect: `descriptor.wire_title` is applied first and mapper-resolved `title` last, so title wins deterministically and matches T05's checkpoint-then-hello resolution"; its reopen trigger is "if the contract specifies descriptor precedence or a different title-resolution order."
- **Contested classification** — reviewer finding 2(b): the reviewer's classification ("silently discarded contradictory input") versus mine ("documented containment, not a mapper bug": `Phase::Idle` cannot hold open tools and `on_turn_ended` drops them by construction, so a fold may legitimately close a turn while a tool is still active). Both are recorded; the code fixes the diagnosed wart while declining the assertion, and the reviewer explicitly accepted the disposition at pass 2. No escalation was triggered: the reviewer did not classify it above the line and it carries no non-deferrable consequence.
- **Escalation** — none. The loop converged inside its two-pass budget; no pass-3 request arose and no finding was carried unresolved past pass 2.

## Commit

**Commit** — the single T04A commit on `omp-t4a`, message `T04A: add atomic checkpoint observation`, containing only the five owned session-state files plus this report (`deferred.md` unchanged, so not included). The commit is named **pending bookkeeper reconciliation**: this report embeds no self-hash, and the commit was not amended afterwards.

## Gate decision

**PASS — the seam meets contract `T04A-atomic-checkpoint.md` version 2 and delivery profile version 1 with no unresolved consequential finding.** The definitive `luna-high` reviewer (route `openai-codex/gpt-5.6-luna:xhigh`, user decision RV-1) returned YES over the committed revision with zero findings, and the substitute reviewer that ran the loop while that route was quota-blocked had returned YES at both of its passes; every finding above the depth line was fixed and re-verified in the isolated workspace, and all three preserved frame challenges are contract-anchored tensions with named reopen triggers rather than implementation defects.
