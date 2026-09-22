# T06 — Independent omp health model and caller widening

**Contract version** — 2

**Context** — goal: add an isolated omp listener-health lane and mechanically widen every existing health callsite · who uses it: T7 runtime, T8 header, shell/JSON consumers · scale: one watch channel, one reporter per listener · criticality: must not regress opencode/Claude health or claim liveness from traffic content

**Source authority** — `PLAN.md` §§3, 6–9, 11 T6, 12 G5, 13–14; `docs/specs/dashboard/omp.md` R18, R23–R24; shared health conventions.

**Production reference** — `crates/dashboard/src/health.rs:20-184`; audited `health_channel()` and `HealthSnapshot` sites at revision `00dc226048ca2f072f10b3dcf1fe49edb2fa7aed`.

**Delivery profile** — run `delivery-profile.md` version 1

**Boundaries** — owns semantic changes only in `health.rs`; owns mechanical signature/literal/destructuring fixes at every audit-found caller. `main.rs` ownership is **only** the `health_channel()` destructuring statement (currently line 86), strictly before T7. No new tests/cases; existing fixtures may gain the required omp value.

**Conventions** — side-specific reporters mutate only their fields; shell derives point-in-time state; no traffic freshness timer for omp; preserve public opencode/Claude behavior and the existing `agentgrid --json` schema/serialization; update CONTRACT comments when signature changes.

**Skills to read and apply** — `code-quality`

**Gate** — report-only (refine-loop)

**Dependencies** — T00

## File tree

```text
crates/dashboard/src/health.rs
crates/dashboard/src/main.rs                         # health_channel destructuring hunk only
crates/dashboard/src/claude/listener.rs              # destructuring only
crates/dashboard/src/opencode/mod.rs                 # destructuring only
crates/dashboard/src/opencode/mod_tests.rs           # mechanical existing fixtures only
crates/dashboard/src/json_stream/change_detect.rs    # HealthSnapshot literal only
crates/dashboard/src/json_stream/dto.rs              # HealthSnapshot literal only
crates/dashboard/src/json_stream/sink.rs             # destructuring only
crates/dashboard/src/mosaic/mod_tests.rs             # existing health fixture only
crates/dashboard/src/shell/reclassify_tests.rs       # existing health fixture only
crates/dashboard/src/shell/reclassify_lease_tests.rs # existing health fixture only
crates/dashboard/tests/json_stream_failure.rs        # existing health fixture only
# plus any additional repository audit hit that destructures health_channel(),
# constructs HealthSnapshot, or directly calls a widened derive function.
```

## Skeleton

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OmpState { Listening, Unavailable }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RawObs {
  // existing fields unchanged
  pub omp_bound: bool,
  pub omp_alive: bool,
}

#[derive(Clone)]
pub struct OmpReporter { sender: watch::Sender<RawObs> }
impl OmpReporter {
  pub fn set_bound(&self, bound: bool);
  pub fn set_alive(&self, alive: bool);
}

pub fn health_channel() -> (OpencodeReporter, ClaudeReporter, OmpReporter, HealthReceiver);
pub fn derive_omp(bound: bool, accept_loop_alive: bool) -> OmpState;

pub struct HealthSnapshot {
  pub opencode_state: OpencodeState,
  pub claude_state: ClaudeState,
  pub omp_state: OmpState,
  // existing age fields unchanged
}
impl HealthSnapshot { pub fn derive(raw: &RawObs, now: Instant) -> Self; }
```

A dedicated omp alive guard may mirror `ListenerAliveGuard` if T7/T3's listener lifecycle consumes it; it must affect only `omp_alive` and clear on all exits.

## Behavioral contract

- Omp is `Listening` iff endpoint successfully bound and accept loop is alive; otherwise `Unavailable`. No raw-record timestamp, quietness, reconnect status, session presence, or other harness field influences it.
- `OmpReporter` mutations preserve every opencode/Claude field; their reporters preserve omp fields. Closed watch receivers make reporter mutation harmless.
- `health_channel` returns reporters in stable order `(opencode, claude, omp, receiver)` and initializes omp unbound/not alive.
- `HealthSnapshot::derive` adds `omp_state` while preserving existing derivation and age semantics byte-for-byte conceptually.
- Every existing destructure/literal compiles after adding the fourth reporter/field. Fixtures choose explicit `Listening` or `Unavailable` consistent with their prior “healthy/degraded” purpose; no assertion is added merely for coverage.
- Main hunk binds `omp_reporter` for T7 but does not start, bind, report, or shut down omp.
- **Public JSON compatibility** — `omp_state` is internal health used by the TUI header in this run. Existing `json_stream::dto`/comparable serialization remains byte-for-byte schema-compatible: do not add an omp field, rename a field, change enum text, or make omp-only health transitions trigger a JSON update. JSON fixture literals gain an internal `omp_state` only to construct `HealthSnapshot`; their serialized expected objects stay unchanged.

## Expected failures

Bound-only, alive-only, or neither derive `Unavailable`; only both true derive `Listening`. Reporter drop/channel close does not panic. No health failure changes process outcome or another harness state.

## Must not

- T6 must not add runtime listener wiring, imports/calls to omp startup, handle vectors, shutdown changes, or any other `main.rs` hunk; T7 owns them after T6.
- Do not change mosaic production header (T8), public JSON DTO/comparable/schema/serialization, other harness semantics, session staleness, W/heartbeat, or create tests.
- No edits beyond audited signature callers/mechanical fixtures.

## Acceptance evidence

A complete search ledger lists every `health_channel()`, `HealthSnapshot {`, and widened derive callsite and its disposition. Scoped crate compile is the focused proof allowed by PLAN; do not run workspace-wide tests/lint/fmt. Existing derive matrix inspection shows four omp combinations.

## One-task commit instruction

After health-half G5 review passes, commit `health.rs` plus only the enumerated/audit-proven mechanical caller hunks in one T06 commit. Record exact `main.rs` hunk; T7 must follow serially.

## Review Frame

**As of:** contract version 2

**Context:** Independent omp health lane plus mechanical caller widening.

**Expectations:** Confirm bound-and-alive derivation, reporter field isolation, complete caller audit, exact `main.rs` hunk, unchanged other-harness semantics, and byte-compatible public JSON behavior.

**Depth:** Moderate structural review with focused compile evidence because omissions break integration while semantic widening could regress unrelated consumers.

## Implementation gate criteria

- Full caller audit and exact main ownership.
- Independent health state with no traffic-derived semantics.
- No new tests or runtime wiring.
