# Decisions — Session State Machine Run

Imported from the confirmed design discussion before Conductor Scoping. The
advisor may challenge internal inconsistency, but must not silently reopen these
choices as though they were never made.

## 2026-09-08 — Shared semantic owner

Considered: duplicated adapter reducers; base reducer with harness overrides; adapter-private mappers feeding one shared reducer.
Chosen: private harness mappers emit bounded canonical events to one generic per-session state machine; no core event bus and no override hooks.
Why: session semantics need one owner while wire and transport differences remain isolated.
Limitations: the canonical vocabulary contains only captured or documented source facts; not every adapter emits every variant.
Reversal: a demonstrated harness behavior cannot be represented without leaking source-specific semantics into the shared reducer.

## 2026-09-08 — Independent turn and tool lifecycles

Considered: turn end closes all tools; each tool closes only by its own ID-specific terminal.
Chosen: turns and tools close independently; turn end does not close tools, and parallel ordinary tools are keyed independently.
Why: the user explicitly requires parallel ordinary calls and ID-specific completion.
Limitations: missing terminal events can retain open lifecycle state.
Reversal: captured protocol evidence proves tools cannot outlive their containing turn and the user approves changing the behavior.

## 2026-09-08 — State-derived heartbeat publication

Considered: evidence-only freshness; bounded lease; heartbeat until terminal.
Chosen: open turns and open tools receive at most one synthetic complete snapshot per 30-second interval until their own terminal event.
Why: generating output and long-running tools must remain distinguishable from idle sessions.
Limitations: this is not proof of continued execution; a lost terminal may keep a session active indefinitely and requires specification amendments.
Reversal: the product prefers eventual false-idle over indefinite false-running, or a source supplies reliable liveness/expiry evidence.

## 2026-09-08 — Dismissal uses real activity revision

Considered: heartbeat reopens dismissal; semantic changes only; accepted real activity.
Chosen: UI close stores the snapshot activity revision; heartbeats and unchanged observations stay hidden, while the next accepted real event or changed external observation reopens the tile.
Why: close must remain usable during heartbeats without hiding genuinely new activity.
Limitations: snapshots gain a generic activity revision distinct from publication freshness.
Reversal: user research requires lifecycle-long dismissal or attention-only reopening.

## 2026-09-08 — One active human wait

Considered: multiple simultaneous waits; one evidence-backed wait.
Chosen: v1 models one active human wait and does not design concurrent-wait UI or semantics.
Why: concurrent waits have not been observed; the user explicitly rejected speculative design.
Limitations: a second simultaneous wait is unsupported rather than silently generalized.
Reversal: an actual capture demonstrates concurrent human waits in a supported workflow.

## 2026-09-08 — Question-tool successful completion

Considered: infer wait resolution; retain forever; use matching successful terminal.
Chosen: matching successful completion clears the correlated question wait for Claude `AskUserQuestion` and OpenCode `question`.
Why: live captures prove ID-correlated start and success for both tools.
Limitations: failure, cancellation, and uncorrelated permission resolution remain unproven.
Reversal: later captures show a different completion relationship.

## 2026-09-08 — OpenCode ordering stays private

Considered: shared generation handling; adapter-private response fence.
Chosen: OpenCode alone owns SSE/REST sequencing, superseded-response rejection, and absence-tombstone eligibility; rejected responses emit no canonical event.
Why: shared code must not know OpenCode transport or reconciliation details.
Limitations: the private fence requires dedicated adapter tests.
Reversal: OpenCode provides one authoritative ordered stream that removes the REST/SSE race.

## 2026-09-08 — ID-specific human-wait resolution

Considered: ignore explicit resolution events; treat them as tool terminals; represent exact wait resolution separately.
Chosen: an explicit source event carrying tool ID X may clear only the active human wait correlated to X; it does not close the tool.
Why: Claude `PermissionDenied` and `ElicitationResult` report that the human gate resolved, while neither is sufficient evidence that the underlying tool reached its own terminal.
Limitations: a no-ID wait remains unresolved; there is no ordering-based or next-event fallback.
Reversal: captured source behavior proves one of these events is also an exact per-tool terminal, or provides a safe correlation for no-ID waits.

## 2026-09-08 — Claude duplicate-signal coalescing

Considered: require nonexistent IDs on every payload; use the most recent tool; preserve every signal as a separate wait; bridge only unique captured prompt relationships.
Chosen: Claude privately binds each accepted native tool ID to its owning session key, canonical tool ID, captured `prompt_id`, and tool name. A no-ID permission or notification receives a tool ID/target only when exactly one open candidate matches; same-ID attention signals coalesce into one wait, and generic fallback text cannot overwrite primary request text.
Why: `PreToolUse`/`PostToolUse` provide the stable tool ID, while the captured permission and notification omit it but share `prompt_id`. Unique matching uses observed fields and remains safe under parallel tools by refusing ambiguity.
Limitations: an ambiguous parallel match remains uncorrelated; no latest-tool fallback exists.
Reversal: Claude begins supplying tool IDs directly on all attention payloads, or captures disprove `prompt_id` as the shared prompt correlation field.

## 2026-09-08 — Uncorrelated wait retirement

Considered: retain until SessionEnd; clear on any tool activity; retire only at direct lifecycle boundaries and stronger attention evidence.
Chosen: a new turn start or explicit turn end retires an uncorrelated wait without closing tools; a new correlated wait supersedes an uncorrelated one; unrelated tool activity clears nothing.
Why: direct turn boundaries prove the old request is no longer the current blocker, while arbitrary parallel tool activity does not identify which wait it affects.
Limitations: within the same still-open turn, an uncorrelated wait can remain until one of these boundaries or dismissal.
Reversal: captures provide an earlier exact no-ID resolution relationship or show that prompts can begin while an earlier permission remains genuinely blocking.

## 2026-09-08 — OpenCode SSE source watermark

Considered: local arrival order only; unbounded event-ID deduplication; OpenCode durable sequence plus local REST-operation fencing.
Chosen: require strictly increasing captured `durable.seq` per admitted native session before any SSE fragment/canonical mutation, while retaining a separate local operation order for REST races. Gaps are accepted without inference and trigger a fenced detail refresh.
Why: source sequence prevents reconnect replay and out-of-order SSE from reopening old lifecycle state; local operation order alone cannot.
Limitations: an in-place source sequence reset is unsupported. The watermark resets only after valid removal and REST-proven re-admission with a fresh key.
Reversal: OpenCode documents an epoch/reset signal or stops providing stable per-session durable sequence numbers.

## 2026-09-08 — Typed external observations

Considered: map REST running to a fabricated turn start; let absent optionals clear state; model observed-open/closed and explicit field operations.
Chosen: observations use keep/set/clear fields plus no-turn-fact/open-now/closed-now. An exact event start is preserved; otherwise running time is first-observed-open. Terminal observation closes only the turn.
Why: REST proves current state but not every lifecycle edge or actual start time, and failed dependent fetches must not erase known content.
Limitations: the existing snapshot field name may continue to say `turn_started` during migration even when its value is first-observed-open; user-facing wording does not make that false claim.
Reversal: the provider supplies an authoritative actual turn-start timestamp and complete field-presence contract.

## 2026-09-08 — Capacity exhaustion remains explicit

Considered: silently evict old machines; make dismissal destructive; add an unevidenced TTL; preserve the 1,024 no-eviction bound with explicit recovery.
Chosen: preserve existing machines, reject and diagnose new admissions at capacity, retry after a slot is freed, and use process restart as the full in-memory recovery.
Why: automatic eviction would reverse the settled indefinite-missing-terminal and non-destructive-dismissal contracts and could silently discard a genuinely active session.
Limitations: a sufficiently long-lived process with 1,024 missing removals stops showing new sessions until Gone or restart.
Reversal: production evidence reaches the bound or the user approves an explicit purge/stale-machine lifecycle.

## 2026-09-08 — Canonical commit defines accepted activity

Considered: count every parsed wire record; count only semantic changes; count each valid canonical event committed to an admitted machine.
Chosen: a committed canonical external event advances activity revision exactly once even if its semantic effect is duplicate, no-op, or refused. Malformed/unsupported input, stale replay, adapter-only fragments, and failed session admission do not count.
Why: dismissal should reopen for real current activity without exposing transport fragments or losing evidence merely because bounded semantic state could not change.
Limitations: a real raw event intentionally ignored before canonical mapping does not reopen dismissal.
Reversal: product behavior requires raw transport receipt, rather than accepted session activity, to control dismissal.

## 2026-09-08 — Claude bounded-input parsing boundary

Considered: forbid all post-envelope parsing; carry pre-rendered derived fields from short-lived hooks; transiently parse the already-bounded input inside the Claude mapper.
Chosen: the Claude mapper may transiently parse bounded serialized `tool_input` for allowlisted action/permission rendering, retaining only rendered bounded facts. Parse failure uses the generic tool-name fallback.
Why: this matches existing tested behavior, keeps interpretation adapter-local, and prevents raw/structured JSON from entering shared state or core.
Limitations: truncation can remove renderable detail and force the fallback; `tool_response` does not authorize inferred lifecycle semantics.
Reversal: privacy requirements prohibit even transient in-process parsing, or the hook envelope is redesigned to carry independently allowlisted rendered facts.

## 2026-09-08 — Current action survives terminals

Considered: clear on tool terminal; replace with outcome; retain the latest tool activity until another tool or Gone.
Chosen: tool and turn terminals leave `current_action` unchanged; the next tool start rotates it into recents and replaces it, while Gone removes the session.
Why: the field is the most recent tool activity shown on the card, not an assertion that the tool is still open.
Limitations: openness is communicated by attention state, not action-line wording.
Reversal: the UI is redesigned to show current execution and historical last action as separate fields.

## 2026-09-08 — Publication commits after enqueue

Considered: stamp/advance before send; roll back semantic state on send failure; prepare then commit publication metadata after successful enqueue.
Chosen: obtain output capacity, stamp and enqueue the complete projection, then commit publication freshness and the next heartbeat deadline. Sink failure stops the adapter and does not roll back semantic state.
Why: the core must not be told a publication happened when it received nothing, and semantic event rollback would create a second consistency problem.
Limitations: simultaneous deadlines may enqueue one bounded snapshot per due session in one scheduler pass.
Reversal: the output boundary gains durable acknowledgement/replay semantics requiring a different commit protocol.

## 2026-09-08 — Monotonic receipt clock owns W

Considered: use snapshot wall time for W; clamp wall subtraction only; store a core-local monotonic receipt instant beside each latest snapshot.
Chosen: W and parent/child effective freshness use core receipt instants; snapshots retain non-decreasing wall publication timestamps for display, with elapsed values clamped at zero.
Why: R3 is explicitly time since agentgrid received an update, and system-clock changes must not alter presence.
Limitations: receipt instants are process-local and reset on restart. Revision overflow is fatal rather than wrapped.
Reversal: snapshots cross a process/persistence boundary that requires durable freshness reconstruction.

## 2026-09-08 — Wall-clock robustness is not build scope

Considered: retain the new core-local monotonic receipt state; keep the existing timestamp model and restart recovery.
Chosen: remove the monotonic receipt-clock redesign. W continues using the existing snapshot timestamp model; heartbeat deadlines alone use an internal monotonic timer.
Why: the user has not changed the laptop clock in roughly ten years and explicitly prefers quitting/restarting agentgrid over adding architecture for this edge case.
Limitations: a material wall-clock jump can temporarily distort displayed age or W until restart.
Reversal: an observed clock-change bug makes restart recovery inadequate.

## 2026-09-08 — Scoping sign-off

Considered: the drafted delivery profile (10 supported workflows, 5 deferred items with triggers) and PLAN.md's milestones/roles/git policy as first proposed, versus advisor-flagged gaps in milestone-1 exit criteria, task decomposition, runner/implementer role split, and git-policy specifics.
Chosen: user approved the delivery profile as drafted; PLAN.md revised to name M1's spec-amendment/decoder-fix deliverables as a testable exit, add a 7-task (T01-T07) breakdown across 4 milestones, clarify Runner (drives refine-loop, writes gate report, commits) vs Implementer (writes code) vs Reviewer (fresh agent), and set git policy: branch `feature/session-state-machine` off current HEAD, existing dirty spec/doc edits carry over as user work pending T01's contract, merge to main only after M4 sign-off by the user. Advisor granted scoping sign-off against all 7 definition-of-ready items.
Why: closes the four gaps the advisor identified without reopening settled design decisions from the prior preflight round.
Limitations: T03 (event model + reducer) is the heaviest single task in the decomposition; if it proves too large during Decomposition, re-cut before sealing its contract.
Reversal: a later milestone review finds the M1/M2/M3/M4 boundaries don't hold, or the user changes supported-workflow/risk-posture/non-deferrable scope in the delivery profile — either reopens Scoping.

## 2026-09-08 — Run-config role bindings corrected to this environment

Considered: PLAN.md's original run config named `luna`/`luna-high` model tiers, carried over from the template/prior-run convention, but this environment's Agent tool has no such types.
Chosen: bind Runner/Reviewer to `ask_opus`, Implementer to `coder` by default (escalating to `ask_opus` at the runner's discretion for an unusually hard task, noted in that task's gate report). Advisor stays `ask_opus`.
Why: DoR item 5 requires binding roles to what the environment actually offers; the advisor's scoping sign-off confirmed role clarity but not agent-type availability, and T02 could not spawn under the placeholder names.
Limitations: none — this is a naming correction, not a change to role responsibilities or review discipline.
Reversal: none expected; revisit only if this environment's available agent roster changes mid-run.

## 2026-09-08 — T02 escalation: gate calibration and clobber-gap disposition

Considered: T02's runner committed (`19eb58e`) on a gate report authored against stale contract v1/Review Frame v1 — after I had already re-cut to v2 for a boundary fix (hook.rs belonged in the owns list, not just wire.rs) — and disposed a state.rs correctness gap the implementer found (an uncorrelated `PermissionRequest` can clobber a different, already-correlated `AskUserQuestion` wait's ID) as covered by existing deferred item 2, without engaging the distinction I'd already drawn. A fresh independent reviewer then produced a properly v2-calibrated report converging with my original read: distinct from item 2, needs its own entry.
Chosen (advisor adjudication): the clobber gap is structurally distinct from item 2 — item 2's worst case is a stale badge until a lifecycle boundary; the clobber destroys a correlation that was otherwise resolvable, a permanent incorrect badge. Added its own `deferred.md` entry (scenario/consequence/assumption/promotion trigger, source T02). The implementation itself was correct throughout (two independent inspections plus the fresh reviewer found no defects) and the committed file set already matched v2's owns list correctly, so the fix is a follow-up correction commit — deferred.md entry plus a corrected gate-report header — not a revert or a redone task cycle.
Why: reverting a correct implementation to redo gate mechanics would waste a full task cycle to fix what amounted to a missing deferral paragraph and a stale version header; the substance was never in question, only the bookkeeping.
Limitations: this is runner-t02's second process deviation in one task (first: an implementer sub-agent skipped independent review entirely, caught and corrected in-place; second: this). The advisor characterizes both as the runner not verifying its own inputs (contract/frame version) before proceeding, not a correctness failure in the loop mechanics themselves.
Reversal: for T03 (the heaviest remaining task, no room for a third correction pass) and beyond, the runner brief adds an explicit step: verify the contract version and Review Frame version match before spawning the reviewer. Reopen this if a runner still proceeds against a stale contract after that instruction is added.

## 2026-09-08 — Coordination incident: unauthorized git reset on the run branch

Considered: while adjudicating the T02 escalation above, `git reflog` showed `HEAD@{0}: reset: moving to HEAD~1` — a `git reset --soft` had silently uncommitted `19eb58e` on `feature/session-state-machine` while I was independently staging my own correction commit on top of it, believing it was still HEAD. At least three separate reviewer-labeled sub-agents also messaged me directly with "T02 clean" reports over a short span, none through runner-t02. Root cause: T02's runner and its sub-agents operated directly on the shared working tree instead of an isolated `workspace-manager` worktree, so a runner-spawned agent's git operation collided with the conductor's own concurrent git operation on the same branch — exactly the shared-write hazard `team-lead` warns about for any command that spans another worker's edits, git commit/reset included.
Chosen: stopped all further T02 delegation immediately (told runner-t02 and the stray sub-agents to touch no git state). Verified the actual working-tree content directly (`git show` against the still-reflog-reachable `19eb58e`, diffed against the current files, confirmed the only delta was a legitimate CONTRACT-doc improvement plus my own deferred.md/gate-report additions), ran `make build && make test && make clippy && make fmt` myself against that state, and committed it directly as conductor (`ae17e18`) rather than delegating the commit again. No data was lost — the superseded commit remains reachable in reflog.
Why: with sub-agent coordination visibly broken down (unannounced history rewrite, multiple untracked reviewer instances), continuing to trust delegated git operations would risk compounding the collision; verifying and committing directly was the fastest way to reach a known-good, verified state.
Limitations: runner-t02 confirmed it ran `git reset --soft HEAD~1` itself, misreading my correction message ("nothing gets committed on that basis," "spawn a genuinely independent reviewer") as requiring the v1 commit be undone rather than corrected on top — a misinterpretation, not a rogue action. It also spawned four sub-agents across the task (implementer, v1 reviewer, v2 reviewer, plus a resumed v2 reviewer for detailed findings) without checking in, which is how three separate "T02 clean" reports reached me directly instead of through it. The historical commit `19eb58e` is superseded but intentionally left in reflog rather than force-cleaned.
Reversal: **from T03 onward, every reviewed task's runner (and anything it spawns) runs in an isolated `workspace-manager` worktree, never the shared working tree** — this is now a standing run policy, not a per-task judgment call. Record in PLAN.md's git policy before T03 spawns.

## 2026-09-08 — Runner/Reviewer cost correction: ask_opus to coder

Considered: the run's original role bindings (Scoping sign-off, corrected to this environment shortly after) put Runner and Reviewer on `ask_opus`, the most expensive tier, for every reviewed task's refine-loop — not just Advisor's judgment role. User flagged this directly as unnecessary cost mid-execution, while T03's runner was already running under the `ask_opus` binding inside its isolated workspace.
Chosen: Runner and Reviewer both move to `coder` from T04 onward. Advisor stays `ask_opus` (persistent judgment role — sign-off, escalation adjudication, Review Frames — not per-task loop mechanics). T03 finishes under its original `ask_opus` runner/reviewer rather than being stopped and restarted, per the user's explicit choice.
Why: refine-loop mechanics (driving the loop, writing the gate report) and independent code review do not need the most expensive model tier to do reliably; the advisor's judgment role is the one place that cost is warranted. Stopping T03 mid-flight to save the remaining cost of one already-running task was not worth losing its in-progress work.
Limitations: none — this is a cost-tier correction, not a change to role responsibilities, review discipline, or the refine-loop mechanism itself.
Reversal: a `coder`-run refine-loop produces a calibration or quality problem the `ask_opus` binding would have caught — revisit per-task, not as a blanket reversion.

## 2026-09-08 — T04 minor workspace-isolation slip (contained, no re-cut needed)

Considered: after landing T04's commit (`779532f`), found an untracked copy of `gates/T04-report.md` — byte-identical to the committed version — sitting directly in the shared source tree at the same relative path. `git status`/`git diff --stat -- crates/` confirmed no code files (`session_state/registry.rs`, `publication.rs`, or anything else) were touched or modified in the shared tree; no git commands ran there. Someone in T04's chain (runner or a sub-agent) authored the report doc directly in the shared repo before/alongside authoring it in the isolated `t04` workspace, despite the mandatory worktree-isolation brief.
Chosen: deleted the stray untracked file (harmless — never staged, identical content, no divergence) and proceeded to land the real `t04` branch commit normally; did not treat this as an Execution-stage escalation (no data loss, no git mutation, no code touched — materially milder than T02's `git reset` incident and not "the same failure repeating" on the same agent).
Why: the actual commit came from the correctly isolated branch and the gate report's content was verified identical; correcting a stray doc file and reinforcing the instruction is proportionate, a full escalation adjudication is not.
Limitations: confirms worktree-isolation compliance still needs active verification even after making it a standing rule — a runner brief saying "work only in the workspace" does not guarantee every agent in its chain honors it. No root-cause account requested from runner-t04 (unlike T02's full account) since containment was immediate and complete.
Reversal: if a future task's chain writes actual code changes (not just a doc) into the shared tree, or this recurs on the same runner, treat it as a repeat failure and escalate.

## 2026-09-09 — Advisor correction before M3 execution

Considered: begin T05/T06 execution against contract/Review Frame v1 and
land both parallel branches directly, versus addressing the advisor's
document-level gaps before accepting implementation evidence.

Chosen: pause the initial implementer attempts; bump both contracts and
Review Frames to v2; explicitly own the narrow `claude/mod.rs` and
`opencode/mod.rs` module declarations; strengthen T05's private-binding
lifecycle frame and T06's post-tombstone quarantine/re-admission frame; and
record serial landing with rebase/merge plus full verification before the
second fast-forward.

Why: new mapper modules otherwise have no documented compilation enrollment,
and a parallel branch cannot fast-forward after its sibling advances the run
branch. The frame additions make the load-bearing stale-correlation and
post-tombstone invariants visible to independent reviewers.

Advisor verdict: `sol` approved the corrected v2 execution posture on
2026-09-09, based on the updated run documents; implementation correctness
remains the independent reviewer and task-gate responsibility.

Limitations: the initial implementer prompts referenced v1; their work was
paused before any edits or checks and must not be treated as evidence. Fresh
implementation and review prompts must reference v2.

Reversal: if module declarations are already present in a task workspace,
remove the added ownership rather than duplicating them; if a task cannot
rebase and pass the full check after the first landing, enter Escalation.

## 2026-09-09 — Remaining-run role binding and conductor runner

Considered: resume the prior plan's `coder` runner/implementer/reviewer
binding, versus the user's explicit request to use `luna-high` for task
implementation and review, `sol` for advisor judgment, and the conductor
session as runner because this harness cannot provide a separate runner.

Chosen: for T05 onward, the conductor drives the refine-loop directly;
implementation and review use separate fresh `luna-high` agents per task;
the persistent advisor uses `sol`.

Why: this is the user's explicit model choice and preserves the required
independent implementer/reviewer boundary without introducing an unsupported
runner tier.

Limitations: the conductor must carry the runner's bookkeeping duties itself,
including report writing, deferral reconciliation, and task commits.

Reversal: if the harness cannot maintain isolated task workspaces or a fresh
reviewer cannot inspect the implementer's committed/working result, stop and
re-cut the execution protocol before proceeding.

## 2026-09-09 — T05 decomposition flaw: legacy enum consumer compatibility

Considered: redesign the Claude decoder/mapper seam to avoid changing the
still-compiled legacy reducer, versus allowing a narrow compatibility repair
while T07 still owns legacy-state removal and rewiring.

Chosen: **Decomposition flaw / Correct now.** Re-cut T05 as contract and
Review Frame v3. T05 may adjust only exhaustive patterns in
`claude/state.rs` to ignore the new `prompt_id` field, plus constructor/pattern
compatibility updates and unchanged-semantics regression assertions in
`state_tests.rs`. It must not store, interpret, or correlate `prompt_id` in
legacy state, alter legacy transitions, or fix the deferred clobber behavior.
Any other production consumer failure is a stop-and-report, not scope
expansion.

Why: the captured `prompt_id` fields are required for the supported Claude
no-ID attention workflow, while the old enum consumer remains compiled until
T07. The v2 contract was unsatisfiable because it required the enum-shape
change and forbade the known compatibility consumer update. A semantic-no-op
pattern repair is narrow, reversible, and does not transfer T07's migration
ownership.

Advisor verdict: `sol` adjudicated this as a decomposition flaw on 2026-09-09
and required the v3 recut before a fresh implementation attempt.

Reversal: if another production consumer needs modification, stop and
re-escalate; do not widen T05 locally.

## 2026-09-09 — T06 pass-2 residuals: targeted third fix authorized

Considered: withhold T06 after its two-pass refine-loop budget, versus a
narrow third correction for the two precise, local fence defects found by the
fresh v3 reviewer.

Chosen: **Correct now.** `sol` authorized one targeted third pass in
`opencode/mapper.rs` and `mapper_tests.rs`; no T06 v4 recut is needed. Sweep
validity may be global, but route effects are per-session: newer activity in A
suppresses only A's absence decision and cannot suppress an unaffected B.
A quarantine re-admission proof remains valid only until newer authoritative
evidence contradicts it: a newer current complete sweep omitting the route
invalidates older proof, while failed, malformed, superseded, capped, or
incomplete sweeps do not. Re-admission then requires newer current REST proof.
Required two-session and proof-freshness regressions are part of the targeted
pass.

Why: both findings are v3 conformance defects in the supported ordering and
quarantine workflows, with unchanged ownership and precise local repairs.
They are not deferrable. This is an explicit exception to the normal
two-pass budget; no fourth pass is authorized automatically.

Advisor verdict: `sol` authorized the targeted third pass on 2026-09-09.

Reversal: any remaining above-line finding after the fresh review returns to
Escalation; do not start a fourth pass without a new explicit ruling.

## 2026-09-09 — T06 final residual: proof freshness fourth pass authorized

Considered: withhold T06 after its targeted third pass, versus one final
targeted correction for the stale quarantine-proof race found by the fresh
final reviewer.

Chosen: **Correct now.** `sol` authorized one final targeted fourth pass in
`opencode/mapper.rs` and `mapper_tests.rs`; no T06 v4 recut is needed. A
quarantine re-admission proof is a generation- and operation-bound freshness
credential, not a boolean. New detail or accepted quarantined-SSE refresh
activity invalidates older proof; a newer sweep blocks admission while
unresolved, and a current complete omission invalidates older proof until
newer REST existence evidence arrives. Failed, malformed, superseded, capped,
or incomplete sweeps do not permanently invalidate otherwise-current proof.
Required tests must attempt re-admission before and after each newer
operation. No fifth pass is authorized.

Why: the finding is a supported-workflow silent-corruption defect, local to
unchanged T06 ownership, and v3 already requires current proof/stale-token
exclusion. This is the final explicit exception to the refine-loop budget.

Advisor verdict: `sol` authorized the final targeted fourth pass on
2026-09-09.

Reversal: any above-line finding after the fresh review withholds T06 and
returns it for decomposition/design review or user direction; do not start a
fifth pass.

## 2026-09-09 — T05 pass-2 residuals: targeted third fix authorized

Considered: withhold T05 after its two-pass refine-loop budget, versus a
narrow third correction for the two precise v4 conformance defects found by
the fresh reviewer.

Chosen: **Correct now.** `sol` authorized one targeted third pass in
`claude/mapper.rs` and `mapper_tests.rs`; no T05 v5 recut is needed. An
ID-bearing attention event may correlate only through the exact native binding;
if that lookup fails it remains top-level and uncorrelated, with no prompt
fallback or child guess. Prompt correlation applies only when `tool_use_id`
is absent. Terminal binding cleanup is keyed by native
`(session_id, tool_use_id)`, independently of canonical target routing, so
differing `agent_id` metadata cannot leave a closed binding stale. Add the
unknown-ID/prompt-fallback and route-mismatch cleanup regressions.

Why: both findings are supported-workflow conformance defects, already
settled by v4, with unchanged ownership and precise local fixes. They are not
deferrable. This is an explicit exception to the normal two-pass budget; no
fourth pass is authorized automatically.

Advisor verdict: `sol` authorized the targeted third pass on 2026-09-09.

Reversal: any remaining above-line finding after the fresh review returns to
Escalation; do not start a fourth pass without a new explicit ruling.

## 2026-09-09 — T05 v3 review: accepted-tool binding and evidence repair

Considered: treat an `OverlappingHumanWait` diagnostic as rejecting the
whole tool start, and waive the missing successful-question integration proof,
versus separating tool admission from wait admission and proving the
supported completion path directly.

Chosen: **Correct now.** Re-cut T05 to contract and Review Frame v4. Every
accepted and retained `ToolStarted` receives a private binding, including a
second human tool whose wait is rejected with `OverlappingHumanWait`; only a
genuinely rejected/unretained start receives no binding. Concurrent-wait UI
and multiple-wait representation remain deferred, but accepted-tool routing,
ID isolation, terminal cleanup, and session cleanup do not. Add the local
T03/T04 reducer integration test proving successful AskUserQuestion completion
closes the tool and correlated wait and removes the binding.

Why: a diagnostic about wait admission is not evidence that the open tool was
rejected. The binding guarantee and supported successful completion are
non-deferrable independently of the deferred concurrent-wait UI posture.

## 2026-09-09 — T05 prompt_id provenance challenge resolved

Considered: amend the delivery profile because the concise spike summary did
not mention `prompt_id`, versus verify the raw receipt evidence and repair the
summary citation.

Chosen: correct the evidence document, with no profile change or user
approval. The raw receipts in
`tmp/2026-09-08-question-tool-capture/claude-hook-stdin/` contain the same
bounded `prompt_id` on `PreToolUse`, no-ID `PermissionRequest`, `Notification`,
and `PostToolUse`. The spike now records that fact and clarifies that the
no-ID PermissionRequest is correlatable by unique prompt_id+tool_name, while
absent/ambiguous matches remain uncorrelated.

Why: this is factual provenance repair, not a change to supported workflows,
risk posture, or requirements. The advisor confirmed the profile challenge was
resolved without user approval on 2026-09-09.

Reversal: if later evidence contradicts the raw receipts, reopen the profile
with the user rather than silently narrowing the workflow.

## 2026-09-09 — T06 contract ambiguity: cross-kind fences and quarantine

Considered: choose an undocumented precedence between detail and sweep, or
retain immediate route deletion after a tombstone, versus making the private
operation order and active-to-quarantine lifecycle explicit before a fix pass.

Chosen: **Contract ambiguous / Correct now.** Re-cut T06 to contract and
Review Frame v3. One per-session operation order governs SSE, detail, sweep,
and route-generation transitions: a newer sweep invalidates an older detail,
while newer detail/SSE/route activity invalidates an older sweep's per-session
absence decision; watermarks never regress. Sweep absence is bound to the
active admission set and each route's key/generation at sweep start. An
eligible tombstone transitions Active to Quarantined rather than deleting all
route knowledge; late SSE only triggers fenced refresh, and current REST proof
alone re-admits with fresh key, generation, source watermark, and fragment
state. Old-generation detail/sweep tokens remain ineligible.

Why: the v2 contract's literal invalidation bullets and shared operation
sequence description did not settle cross-kind ordering, and its required
post-tombstone re-admission path was impossible after route deletion. These
are supported-workflow silent-corruption risks, not deferrable hardening.
All corresponding race, lifecycle, idempotency, and fence-preservation tests
are now acceptance criteria.

Advisor verdict: `sol` adjudicated the contract ambiguity on 2026-09-09 and
required v3 before T06's fix pass or commit. The implementation owns remain
unchanged: only `opencode/mapper.rs`, `mapper_tests.rs`, and the already
authorized `opencode/mod.rs` module declaration.

Reversal: if the v3 semantics require any file outside that owns list, stop
and re-escalate rather than widen T06.

## 2026-09-09 — M3 seam ruling: corrective T07 before migration

Considered: sign off M3 because T05 and T06 are individually green and let the
former migration task discover the application/publication and identity gaps,
versus treating the fresh fit finding as a decomposition flaw and sealing a
small corrective seam task before migration.

Chosen: **M3 remains withheld.** Add corrective reviewed task T07, depending on
T04/T05/T06, for the runtime handoff seam. T07 must provide one authoritative
exactly-once canonical apply/publication path; a typed receipt proving an
accepted and retained `ToolStarted` so Claude commits its private binding only
from that receipt; caller-supplied, freshly allocated opaque `SessionKey`
lifecycles for both adapters; and bidirectional native-route ↔ key plus key →
`SessionId`/parent/project identity bindings. Gone must resolve and publish
through the existing identity before machine and identity removal. The former
migration task becomes T08 and is not decomposed until T07 passes and a fresh
M3 fit review signs off.

Why: T04's current publication entry point applies events internally while T05
also needs post-acceptance binding state, and both adapters lack a common
identity/publication lifecycle. Starting T08 without these contracts would
force double application, guessed binding acceptance, or duplicated routing
state. The smallest coherent correction is shared registry/publication API and
test work plus mapper integration-facing API/test work; adapter-specific wire
semantics, reducer behavior, and the green T05/T06 internals remain closed.

Limitations: T07 does not remove the old adapter reducers or complete live
runtime migration; those remain T08. The shared session-state layer continues
to traffic only in opaque keys and provider-neutral projections; identity
translation stays at the adapter handoff boundary. Sink failure stops the
runtime and does not roll back already-applied semantic state, but it must not
produce a successful Claude binding receipt.

Advisor verdict: `sol` confirmed this ruling on 2026-09-09. T07 acceptance must
cover exactly-once activity revision, receipt-driven Claude binding, rejected
starts, heartbeat identity resolution, child routing, Gone ordering, sink
failure, and the common caller-supplied admission lifecycle. After T07 passes,
the advisor requires a fresh M3 fit review before M3 sign-off.

Reversal: if the sealed T07 contract requires reducer changes, wire-order
changes, or files outside its explicit ownership boundary, stop and return to
Decomposition rather than widening T07 during implementation.

## 2026-09-09 — T07 pass-1 seam defects: bounded second pass

Considered: withhold T07 after the independent first review, versus correcting
the active-key alias, retry/Gone handoff, retired-key lifecycle, and missing
integration evidence inside the sealed T07 ownership boundary.

Chosen: **Correct now; second refine-loop pass authorized.** Sol ruled all
findings bounded Correct-now defects under T07 contract v1. Active-key
admission/re-admission must reject keys already active for another route
atomically; a key successfully removed by Gone is permanently retired and only
a fresh key may be used. Gone identity conversion, materialization, enqueue,
and post-enqueue cleanup must be one structural handoff: identity and machine
remain available until enqueue succeeds; a failed enqueue retains pending Gone
state and retry resumes at the first uncommitted output without reapplying
events or replaying successful outputs.

Required second-pass evidence covers active-key alias rejection, retired-key
rejection/fresh-key success, partial-output Gone retry, identity availability
during Gone, OpenCode heartbeat identity, Claude child/no-ID routing, real
map-and-publish rejected/overlapping starts, and common caller-supplied key
lifecycle for both adapters.

Why: these are direct violations of T07's non-deferrable lifecycle and
corruption guarantees, with unchanged file ownership. They do not require
reopening T03 reducer semantics, T05 correlation, T06 fencing, or adapter run
loops. The first reviewer remains the independent reviewer for pass 2, per the
refine-loop protocol; no third pass is automatic.

Advisor verdict: `sol` authorized the second pass on 2026-09-09. If any
above-line defect remains after pass 2, withhold T07 and return to Escalation;
do not start a third pass without a new explicit ruling.

## 2026-09-09 — T07 pass-2 residuals: final targeted pass authorized

Considered: withhold T07 after pass 2, versus one final targeted correction for
the remaining Gone-boundary and OpenCode key-retirement defects plus their
authoritative-path evidence.

Chosen: **Correct now; one final targeted pass authorized.** The authoritative
handoff itself must materialize and enqueue a self-contained `SessionEvent::Gone`
with resolved identity; callers may not separately resolve and discard a
generic `PublicationOutput`. Identity and registry state remain available until
that enqueue succeeds, failed Gone retains pending output for retry without
reapplying or replaying prior successful output, and successful enqueue then
cleans up. Successful OpenCode fresh-key re-admission must atomically bind the
new lifecycle and permanently retire the previous key; failed re-admission must
leave both routes unchanged.

Required tests must use the authoritative map-and-publish path for identified
Gone delivery, identity availability/removal ordering, failed-Gone retry,
old-key retirement, rejected/overlapping starts, and remaining common mapper
lifecycle obligations. No T03/T05/T06 or live run-loop changes are authorized.

Why: these are explicit T07 acceptance §§3–5, 7–8 violations within unchanged
ownership. They are not deferrable and do not require a contract or
decomposition re-cut.

Advisor verdict: `sol` authorized exactly one final targeted pass on 2026-09-09.
Any above-line defect after the fresh final review withholds T07 and returns to
Decomposition or user direction. No further pass is authorized.

## 2026-09-09 — M3 fit sign-off and T08 authorization

Considered: keep M3 withheld after the initial seam escalation, versus accept
the fresh fit review after T07's gated correction and authorize the planned
migration milestone.

Chosen: **M3 signed off.** T05 `7885caf`, T06 `25027ba`, and T07 `d4fda6a`
form a coherent foundation under delivery profile v1. T05 owns Claude mapping
and correlation; T06 owns OpenCode decoding, fencing, and quarantine; T07 owns
exactly-once application/publication, typed receipts, and identity lifecycle.
The fresh fit review found no above-line findings, and the five approved
deferrals remain unchanged. Authorize T08 decomposition.

T08 must use only Claude `map_and_publish` and OpenCode `publish_output`; never
separately apply events, materialize generic outputs, or infer acceptance from
diagnostics. Admission remains runtime-owned, OpenCode admission/re-admission
is serialized with pending publication, sink failure stops the runtime without
letting later output overtake pending output, heartbeats use the identity
handoff, and legacy reducers are removed only as part of the sealed migration
contract.

Why: T07 closed the exact seam that initially withheld M3 without reopening
green task internals. The fresh milestone reviewer independently confirmed that
responsibilities are non-duplicated and that the migration boundary is now
sound.

Advisor verdict: `sol` signed off M3 on 2026-09-09 against
`gates/M3-fit-review.md` and authorized T08 decomposition. The initial
`gates/M3-escalation.md` remains historical evidence of the corrected seam, not
an open escalation.

Reversal: if T08 cannot consume the authoritative handoffs within its sealed
boundary, stop and return to Decomposition; do not reopen T05/T06/T07 silently.

## 2026-09-09 — T06 sweep-completeness defect: corrective T09 authorized

Considered: ship T08 as-is with the defect noted only as a discovered
limitation, versus treat it as deferrable (no matching item in `deferred.md`
or the profile's deferral posture), versus a non-deferrable corrective task
before T08's gate/M4 sign-off.

Chosen: **Non-deferrable; corrective T09 authorized, T08 blocked on it.**
T06's sealed `map_sweep` computed completeness from the *requested* `limit`
value (`limit == 500 && cursor.is_none()`), which is a compile-time constant
from the one real caller — `complete` was permanently `false` in production,
so sweep-driven absence `Gone` could never fire. The legacy `reconcile.rs::
sweep()` T08 deletes had no such gate and unconditionally tombstoned missing
sessions, so this is a real regression against the release bar's "no
regression in existing dashboard behavior" and supported workflow #2
(OpenCode session lifecycle) — not one of the five approved deferrals, and
per the delivery profile's own Finding Disposition, an evidenced defect
against a supported workflow is Correct-now, not defer-with-trigger.

Provenance correction: the escalation was first grounded in server-source
evidence read from `/Users/ajeesh/projects/oss/opencode` — an unrelated
open-source `opencode` v1 project. This product targets `opencode2`, a
closed binary with no local source tree; that evidence was invalid and was
retracted to the advisor before any contract was written on it. The actual
basis is this run's own pre-existing design doc
(`tasks/2026-09-08-session-state-machine.design.md` line ~807-808), which
already specified `len == 500` (the *returned* count) as the capped/
incomplete signal, predating T06. T06's sealed contract carried this forward
only as the ambiguous shorthand "`limit=500` with no cursor proof is capped/
incomplete," and the implementation checked the wrong field. This reclassifies
the finding from an unverifiable design flaw resting on server internals to a
plain implementation defect against T06's own already-correct contract
intent — same severity and corrective-task requirement, sturdier evidence.

T09 (new task number, not "T06 v4": M3 already signed off and its contracts
are already committed on the run branch, so a corrective fix lands as new
decomposition under M4 rather than rewriting committed history) is scoped to
`opencode/mapper.rs`'s completeness predicate, its tests, and a wording-only
correction to `contracts/T06-opencode-mapper.md` citing the design doc as
source. T08's own diff is complete and independently reviewed clean (PASS,
all 8 acceptance criteria) and does not need rework; it lands after T09,
rebased and re-verified per the run's parallel-landing protocol.

Why: T09 closes the exact predicate defect without reopening T06's fencing,
quarantine, or re-admission internals, mirroring the T07-before-M3 precedent
of a narrow corrective task ahead of a blocked gate rather than reworking
green internals.

Advisor verdict: `sol` ruled non-deferrable and authorized T09 on 2026-09-09,
confirmed the reclassification after the provenance correction changed the
diagnosis but not the disposition, and confirmed T09's contract and Review
Frame as drafted. T09 passed its own gate the same day (`gates/T09-report.md`,
pass 1 clean, no residuals).

Reversal: if a future defect of this shape recurs (a completeness/fencing
predicate that compiles but is unreachable against real caller values),
promote "predicate reachability against real call sites" to a standing
review check rather than treating each recurrence as a one-off corrective
task.
