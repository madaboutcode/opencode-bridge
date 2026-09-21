# T01 — Shared lease mechanism (M1)

**Contract version** — 1

**Context** — goal: implement the complete bounded-lease mechanism shared by
both harnesses — the two-field freshness/activity split, `MAX_LIFETIME=45min`,
tool/turn lease bases, expiry that revokes without mutating tracked state, both
harnesses' `last_activity_at` write sites, the `last_updated` display
fallback, and non-load-bearing GC-at-boundary hygiene — plus `CONTRACT` blocks
for the touched modules and Rust tests for every M1-tagged property in
`spike-properties.md` · who uses it: every session tile's Running/Stale/Idle
display, both harnesses, is downstream of this mechanism · scale: local
in-process state, no external dependents beyond the two adapters this run
edits next (T02, T03) · criticality: high — this is the invariant the entire
defect fix depends on; must be correct by construction (structurally
enforced), not merely covered by a passing test.

**Delivery profile** — `tasks/2026-09-10-liveness-lease/delivery-profile.md`
version 2 · task override: none. Non-negotiable per the profile: the
two-field split must not collapse into one field under any refactor, even one
that reads simpler.

**Boundaries** — owns: `crates/dashboard/src/session_state/machine.rs` (the
`last_activity_at` field, `MAX_LIFETIME` const, both lease bases, expiry
logic, `last_updated` fallback, GC-at-boundary hygiene, Claude's write site
inside `apply()`, this module's `CONTRACT` block); the `accept_sse` success
path in `crates/dashboard/src/opencode/mapper.rs` (opencode's
`last_activity_at` write site only — not the silence-timeout resync trigger,
that is T03/M3) and that module's `CONTRACT` block; new test code for the
above (inline `#[cfg(test)]` or a new test file under
`crates/dashboard/src/session_state/`). Must not touch: `docs/specs/` (spec
narrative is M4/T04), `claude/mod.rs`, `claude/listener.rs` (tombstones,
degrade selection — T02/M2), `opencode/mod.rs`, any part of `mapper.rs`
outside `accept_sse`'s success path (silence-timeout trigger, `ClosedNow`
`open_tools` clearing — T03/M3), `session_state/registry.rs`,
`session_state/publication.rs` unless a signature change T01 introduces
strictly requires a call-site update there — if so, keep the edit to the
call-site line only and say so in the gate report.

**Conventions** — `make build && make test && make clippy -- -D warnings &&
make fmt` (repo `CLAUDE.md`). "Don't stats-pad — new features need new tests
exercising the new code path": passing pre-existing tests are not evidence
for this task. "Every `GUARANTEE`, `EXPECTS` violation, and failure behavior
gets a test." "Core never sees raw harness wire format — all interpretation
lives in the adapter" — `session_state/machine.rs` stays harness-agnostic;
nothing added here may branch on which harness produced the event. Keep
`CONTRACT`/`GUARANTEES`/`EXPECTS` blocks in the touched modules in sync with
this change (spec-file narrative itself is out of scope for this task — T04).

**Skills to read and apply** — `code-quality`, `writing-unit-tests`.

**Acceptance — done when**
- `last_activity_at` exists and is renewed at exactly two call sites in the
  whole codebase: `SessionMachine::apply()` (Claude) and `Fence::accept_sse`'s
  success path (opencode) — grep-verifiable, and demonstrated by a test that
  fails if a third write site or a `heartbeat_tick`-originated write is
  introduced.
- `MAX_LIFETIME = 45min` bounds both the tool lease (basis: the tool's own
  start time, never renewed by anything else) and the turn lease (basis:
  `last_activity_at`, renewed by any accepted event including idempotent
  duplicates).
- On expiry, the lease stops vouching (heartbeat-eligibility / per-entry
  equivalent returns false) without removing or mutating the tracked
  `open_tools` entry and without asserting a tool/turn finished.
- `last_updated`, on revocation, falls back to `last_semantic_change_at`
  (worst-case latency `max(MAX_LIFETIME, W)`, demonstrated by a test, not
  just asserted in a comment).
- GC-at-turn-boundary removes only already-expired entries at a genuine
  turn-boundary event and is proven non-load-bearing: a test shows a session
  with an orphan expired entry and *no* further turn-boundary event still
  self-corrects via time-based expiry alone.
- `CONTRACT`/`GUARANTEES`/`EXPECTS` blocks in `session_state/machine.rs` and
  `opencode/mapper.rs` reflect all of the above.
- Every M1-tagged property in `spike-properties.md` has a corresponding Rust
  test, referencing the property's id in a comment.
- `make build && make test && make clippy -- -D warnings && make fmt` pass.

**Gate** — report-only (refine-loop).

**Dependencies** — T00 (`spike-properties.md` must exist and be advisor-
approved before this contract's Review Frame is written, so the Frame can
cite exact property ids instead of the source plan's prose count).

## Review Frame

**Context** — M1 is the shared lease core both harnesses depend on
(`session_state/machine.rs` + `opencode/mapper.rs`'s `accept_sse` success
path), implementing properties an adversarial Hypothesis spike already
proved.

**Expectations** — every M1 property (INV1-5, SCN1-3, T2, T3, T6, T7, T8A,
T8B, T9, OC-P1) has a Rust test citing its id; OC-P2, T4, T5, TDUP are
M2/M3, not missing coverage here. CLAUDE-T8A's single-write-site invariant
needs a mechanism that fails on violation (build or test), not a comment.
Ported time literals are relative to `MAX_LIFETIME`, not absolute seconds;
CLAUDE-T7's test uses `MAX_LIFETIME` strictly greater than `W`. OC-P1's
receipt-time basis at `accept_sse` is correct and deliberate, not a
CLAUDE-T3 deviation — no per-frame emission timestamp exists on the
opencode wire, the resulting lateness is bounded and errs safe, and M3's
fenced resync (not an assertion on the basis) is what keeps it safe. See
`decisions.md` for the full three-reason rationale.

**Depth** — any reversion to a source-plan-rejected alternative is a
correctness finding, not a style preference.

Signed off: advisor, 2026-09-10.
