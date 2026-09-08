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
