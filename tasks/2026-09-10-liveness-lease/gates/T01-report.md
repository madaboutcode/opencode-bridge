# T01 — Shared lease mechanism (M1) — gate report

Contract: `tasks/2026-09-10-liveness-lease/contracts/T01-shared-lease-core.md` (v1)
Delivery profile: `tasks/2026-09-10-liveness-lease/delivery-profile.md` (v2)
Loop: refine-loop, implementer=coder, reviewer=coder (separate spawned instances)
Passes used: 1 (clean — no fix pass needed)

## Summary

Built the shared bounded liveness lease in `session_state/machine.rs` (Claude's
write site, both lease bases, expiry-without-mutation, `last_updated`
fallback, non-load-bearing GC-at-boundary) and `opencode/mapper.rs`'s
`Fence::accept_sse` success path (opencode's write site, OC-P1). Diff confined
to the contract's owns list: `machine.rs`, `machine_tests.rs`, `mapper.rs`,
`mapper_tests.rs` — no other file touched, including `registry.rs` and
`publication.rs` (contract-anticipated call-site exception was not needed;
zero edits made there).

Two design tensions were surfaced and resolved during implementation,
documented in `machine.rs`'s "judgment calls" doc section and its
CONTRACT/KNOWN LIMITATIONS blocks:

1. **`Category` (Unknown/Running/Stale/Idle) stays module-private**, not
   wired into the public `snapshot::AttentionState` (which has only
   `Running`/`NeedsYou`/`Idle` and is consumed exhaustively across the crate,
   outside T01's boundary). `category()`/`displayed_last_updated()` are pure,
   `now`-parameterized query methods on `SessionState`, exercised directly by
   this module's own tests. Wiring honest Stale/Unknown into each harness's
   display path is left to M2 (Claude)/M3 (opencode).
2. **No live, timer-driven re-evaluation of the lease** for a session that
   stops receiving events entirely — `category()`/`displayed_last_updated()`
   are only ever evaluated synchronously inside `apply()`, at the triggering
   event's own `observed_at` (CLAUDE-T3's event-time basis) or directly by
   tests. Wiring this into `publication.rs`'s heartbeat/republish path would
   require a `now` parameter threaded through `registry::heartbeat_eligible`'s
   public signature — judged out of T01's boundary as written, not a
   call-site-only change. Documented as a KNOWN LIMITATIONS entry, not
   silently left unmentioned.

Both resolutions were independently reviewed and judged correct against the
contract's boundary and acceptance criteria (see Findings).

## Findings

**Correct now:** none.

**Preserve foundation:** the two-field split (`last_activity_at` vs
`last_semantic_change_at`) is real and distinct, confirmed by direct diff
read — the release-blocking non-negotiable holds.

**Defer with trigger:** none newly filed. `deferred.md` already carries two
relevant entries from T00 (CLAUDE-T5B tool-id-reuse assumption; opencode
receipt-time lease-basis lateness) that this task's implementation is
consistent with; no new deferral needed.

**Reject / informational, not filed:** the reviewer noted that the CLAUDE-T8A
structural test (`claude_t8a_last_activity_at_has_exactly_two_write_sites_in_
the_whole_crate`) guards write-site *count* (a whole-crate text scan for the
literal `.last_activity_at = ` pattern), not *location* — a contrived,
bad-faith refactor that removed the legitimate site while adding an
equal-count illegitimate one elsewhere would evade it. The reviewer judged
this doesn't meet the delivery profile's bar for a loggable finding (no
credible non-adversarial trigger) and I agree — it's superseded in practice
by a stronger, independent, compile-time guarantee: `heartbeat_tick_inner`
(`publication.rs:548`) takes `registry: &SessionRegistry` (immutable), while
`SessionMachine::apply()` requires `&mut self` — the heartbeat path is
structurally incapable of reaching the write site regardless of what the text
scan does or doesn't catch. Not filed to `deferred.md`.

**Contested classifications:** none. The reviewer explicitly reports no
disagreement with either design-tension resolution after independent
verification.

## Evidence

Reviewer independently ran (not restated from the implementer's claim):

- `cargo build --workspace` — clean, no warnings.
- `cargo test -p dashboard --lib` — 653 passed, 0 failed.
- `cargo clippy --workspace --all-targets -- -D warnings` — 6 errors, all
  `let_unit_value` in `crates/dashboard/src/health.rs` (lines 68, 72, 76, 95,
  99, 103) — none of the 4 touched files implicated.
- `rustfmt --check` on each of the 4 touched files individually — clean.
  `make fmt` as a whole still fails on pre-existing, untouched diffs in
  `claude/mapper.rs`, `opencode/mod.rs`, `shell/app.rs`.

I independently re-confirmed the clippy/fmt exceptions are pre-existing and
unrelated to this task before spawning the reviewer: `git stash` (reverting
T01's changes) + `cargo clippy --workspace --all-targets -- -D warnings`
reproduces the identical 6 `health.rs` `let_unit_value` errors on branch HEAD
with zero T01 changes present, then `git stash pop` restored the work
unmodified. This means **`make clippy -- -D warnings` cannot pass as a whole
on this branch** independent of T01 — a pre-existing blocker for anyone
running the full repo-wide gate, not something T01 introduced or is
responsible for fixing. Not a T01 finding; noted here for whoever next runs
the full verification gate on this branch.

Coverage against `spike-properties.md`'s M1-tagged property list (CLAUDE-
INV1–5, SCN1–3, T2, T3, T6, T7, T8A, T8B, T9, OC-P1 — 16 properties): all 16
have a Rust test citing the property id, each independently checked against
the actual spike file's assertions (`spikes/spike_claude_invariants.py`), not
against `spike-properties.md`'s summarizing prose. Two self-reported
adaptations (CLAUDE-T7's duplicate-`ToolStarted` substitution for a tool-
finish vehicle, since real `on_tool_finished` unconditionally advances
`ReduceOutcome::changed()` unlike the spike's Python model; CLAUDE-SCN2's
Category-level self-heals-to-Idle port, since the spike's own
`demo_scenario2` never asserts `Category.STALE` despite `spike-properties.md`'s
row-level prose saying "ages into Stale") were both independently re-verified
against the spike source and judged accurate, not weakened substitutes.

No property-based/Hypothesis-equivalent testing dependency exists in this
repo and none was added (repo CLAUDE.md: no deps without justification);
INV1/INV2/INV4/INV5 are ported as concrete representative cases rather than
randomized trials — a real, acknowledged reduction in coverage breadth versus
the spike's 300–1000 trial runs, not concealed.

## Verdict

**PASS.** Meets every "Acceptance — done when" bullet in the T01 contract,
independently verified (not inferred from absence of findings): two-field
split real, single-write-site structurally enforced (text-scan test plus a
stronger independent compile-time guarantee), `MAX_LIFETIME` correctly bounds
both lease bases in a consistent unit (`i64` epoch-ms), expiry never mutates
`open_tools`/asserts completion, `last_updated` fallback is tested (not just
commented) including the backward step, GC-at-boundary proven non-load-
bearing by a real test (no-further-event self-correction), all 16 M1-tagged
spike properties covered with tests verified against actual spike code, and
CONTRACT/GUARANTEES/EXPECTS/DOES NOT/KNOWN LIMITATIONS blocks in both touched
modules updated in sync.

Committed: `crates/dashboard/src/session_state/machine.rs`,
`crates/dashboard/src/session_state/machine_tests.rs`,
`crates/dashboard/src/opencode/mapper.rs`,
`crates/dashboard/src/opencode/mapper_tests.rs`, this report, and
`deferred.md` (unchanged content, staged for consistency with the owns list).
