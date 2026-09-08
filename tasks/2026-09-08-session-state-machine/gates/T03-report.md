# T03 — gate report

**Task:** Canonical event model and reducer (`session_state/events.rs`, `machine.rs`)
**Reviewer:** independent fresh reviewer agent (Opus), spawned by runner-t03
**Calibration:** delivery profile version 1 / contract version 1 / Review Frame version 1
**Skills applied:** `software-design`, `code-quality`, `writing-unit-tests`
**Implementer:** `coder` (default per PLAN.md run config — no escalation to `ask_opus`)
**Passes:** 2 — pass 1 found two sub-critical test-coverage gaps, both fixed; pass 2 verified fixes and found nothing new
**Verdict:** pass

## Acceptance criteria conformance

### AC1. Closed CanonicalEvent union per design §8.3/§5.1/§5.3 -- PASS

`events.rs` defines `CanonicalEventKind` with exactly the 10 required variants: `SessionStarted`, `SessionObserved`, `TurnStarted`, `ToolStarted`, `ToolProgressed`, `ToolFinished`, `HumanAttentionRequested`, `HumanAttentionResolved`, `TurnEnded`, `SessionEnded`. Every variant carries only provider-neutral IDs, bounded/rendered content, an opaque `SessionKey`, and optional facts. No raw wire types, no unbounded strings, no harness-specific variants. `ObservedField<T>` (`Keep`/`Set`/`Clear`) and `ObservedTurn` (`NoTurnFact`/`OpenNow`/`ClosedNow`) match §4.1. `SessionKey` has `pub(crate)` constructor, no `Deref` or `Serialize`.

### AC2. SessionMachine state shape per §5.1 and Transition per §6.1 -- PASS

`machine.rs` `SessionState` contains: turn (`NoTurn`/`OpenTurn { basis }`), `open_tools: HashMap<ToolId, OpenTool>`, `active_human_wait: Option<HumanWait>`, `terminal_attention`, `current_action`, bounded `recent_actions` ring (cap 16), `files_touched`, `last_user_prompt`, `final_assistant_text`, `activity_revision`, `last_semantic_change_at`, `last_emitted_update_at`, `next_heartbeat_due`. `Transition` carries `target`, `activity_revision`, `activity_advanced`, `semantic_change`, `publication: Publication` (`Silent`/`Snapshot(SessionProjection)`/`Gone`), plus a justified `diagnostic: Option<Diagnostic>` addition for §5.3/§5.5's bounded-diagnostic requirements.

### AC3. Attention precedence per §5.2 -- PASS

`attention()` at machine.rs:843-868 implements: (1) active_human_wait → NeedsYou; (2) any open tool or open turn → Running; (3) stored terminal_attention → NeedsYou; (4) Idle. No tool-name inspection; NeedsKind comes from the event.

### AC4. Event rules per §5.3 -- PASS

Each variant's reduction behavior matches §5.3 exactly. Verified: turn/tool close independence, ID-keyed parallel tools, one-wait invariant with correlated-supersedes-uncorrelated exception, same-ID coalescing (primary kind preserved, primary text not downgraded by fallback), exact-ID-only resolution, `current_action` untouched by terminals and rotated only by next tool start, `TurnStarted`/`TurnEnded` uncorrelated-wait retirement.

### AC5. MAX_OPEN_TOOLS_PER_SESSION = 64 enforced -- PASS

machine.rs:590 checks `open_tools.len() >= 64`. The 65th start returns `Diagnostic::OpenToolLimitExceeded` without eviction, no panic, no partial snapshot. Terminals for retained IDs still apply. Revision still advances once (it is an accepted ExternalEvent).

### AC6. Activity/publication markers per §5.4 -- PASS

`activity_revision` advances exactly once per ExternalEvent (even on semantic no-op or refusal); only on changed state for ExternalObservation. `last_semantic_change_at` updates only on real semantic change. `last_emitted_update_at` is bookkept but not set by `apply()` — publication shell (T04) stamps it. Publication: every ExternalEvent publishes a Snapshot; unchanged ExternalObservation is Silent; changed ExternalObservation publishes a Snapshot; SessionEnded is Gone.

### AC7. §11.2 reducer test scenarios -- PASS

All 12 required scenarios have passing tests in `machine_tests.rs`, split across 25 `#[test]` functions for clarity. Additionally: `SessionStarted` idempotency, `ToolProgressed` no-mutation, `ToolFinished(Failed)` wait preservation, and uncorrelated-wait `HumanAttentionResolved` no-op tests cover CONTRACT guarantees.

### AC8. make build && make test && make clippy && make fmt -- PASS

Full workspace: 678 tests pass, 0 failures. Clippy clean (`-D warnings`). Format clean.

## Documented judgment calls

The implementer documented five judgment calls where the design's pseudocode left room for concrete choices. Each is traced to the motivating design section in `machine.rs`'s module doc:

1. Attention precedence rules 2-3 merged into one Running branch (turn basis preferred when available).
2. Idle's timestamp basis is `last_semantic_change_at`.
3. `TurnEnded`/`ClosedNow` attention fully replaces `terminal_attention` (including to `None`).
4. `ToolOutcome::Failed` does NOT clear a matching human wait — only `Succeeded` does (§5.3 literal reading; behavior change from existing Claude adapter documented for T05 mapper's attention).
5. `Transition` gained `diagnostic: Option<Diagnostic>` beyond §6.1's minimal shape (justified by §5.3/§5.5/§8.5's bounded-diagnostic requirements).

None of these constitute contract violations. Judgment call 4 is the most consequential — it is a deliberate design-conformant departure from the pre-existing `claude/state.rs` behavior, flagged for the future Claude mapper task.

## Pass 1 findings and disposition

| # | Severity | Finding | Disposition |
|---|----------|---------|-------------|
| 1 | Medium | No test for `ToolFinished(Failed)` preserving correlated wait — a load-bearing behavior change from the existing adapter | Fixed: `tool_finished_failed_preserves_correlated_human_wait` added |
| 2 | Low | `HumanAttentionResolved` test covers mismatch but not uncorrelated-wait case (contract AC7 says "mismatched or uncorrelated") | Fixed: `human_attention_resolved_is_no_op_for_uncorrelated_wait` added |
| 3 | Low | `mod.rs` has no formal CONTRACT block | Skipped: below depth line — thin re-export file with descriptive doc comment |

## Pass 2 verification

Both fixes verified correct by the reviewer. No new findings on fresh scan of changed areas.

## Deferred

No new deferrals from T03. All existing `deferred.md` items remain unchanged.

## Skipped

Finding 3 (mod.rs CONTRACT block) — non-load-bearing, thin re-export file.

## Residuals

None.

## Challenges / contested dispositions

None. The reviewer's findings aligned with the delivery profile's disposition scheme. No profile or Review Frame challenges.
