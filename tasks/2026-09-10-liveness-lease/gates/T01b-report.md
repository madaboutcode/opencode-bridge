# T01b — Wire the republish path to the lease (M1) — gate report

Contract: `tasks/2026-09-10-liveness-lease/contracts/T01b-heartbeat-liveness-wiring.md` (v1)
Delivery profile: `tasks/2026-09-10-liveness-lease/delivery-profile.md` (v2)
Loop: refine-loop, implementer=coder, reviewer=coder (separate spawned instances)
Passes used: 1 (clean — no fix pass needed)

## Dead-code / deferral / TODO section (process fix, `decisions.md` "gate-report process fix")

**`#[allow(dead_code)]` verbatim, every occurrence this task introduced or touched, in the touched files:**

- `machine.rs:384` — `fn category(&self, now: Timestamp) -> Category` —
  `#[allow(dead_code)] // exercised directly by this module's M1 property tests; not yet wired into attention()/AttentionState (T01c).`
  **Renamed and retained** (contract-required): comment changed from "(later milestone)" to "(T01c)" — T01c is the specific, already-scoped M1 task that decides `category()`'s display-side fate; this task does not wire it in.
- `machine.rs:420` — `enum Category` —
  `#[allow(dead_code)] // exercised directly by this module's M1 property tests; not yet wired into attention()/AttentionState (T01c).`
  **Renamed and retained**, same reason as above (paired annotation on the type itself).
- `machine.rs:397-398` (pre-change) — `fn displayed_last_updated(&self, now: Timestamp) -> Timestamp` carried
  `#[allow(dead_code)] // exercised directly by this module's M1 property tests; not yet wired into project() (later milestone).`
  **Removed** (contract-required): this task wires it in via `SessionMachine::displayed_last_updated`, called from `SessionRegistry::displayed_last_updated`, called from `publication.rs`'s `heartbeat_tick_inner`'s corrective branch. No longer dead code — confirmed by a clean `cargo clippy -- -D warnings` (no new dead-code warning appeared after removal).
- `machine.rs:299` — `last_emitted_update_at: Timestamp` field —
  `#[allow(dead_code)] // Bookkept for future diagnostic exposure (design §12, deferred item 4); not read yet.`
  **Pre-existing, untouched by this task** — unrelated field, unrelated deferral (design §12 item 4, not this task's scope). Listed here only because it appears in the touched file; the diff does not modify this line.

**No other `#[allow(dead_code)]` exists in any file this task touched.**

**Comments deferring work to a later milestone/task:** none beyond the `category()`/`Category` rename above (which now names `T01c` specifically rather than deferring vaguely). No new "later milestone"-style comment was introduced.

**TODOs introduced or touched by this task:** none. A crate-wide grep for `TODO` in the six touched files returns nothing.

## Summary

Wired T01's already-correct-but-unreachable liveness lease
(`SessionState::heartbeat_eligible(now)`, `SessionState::displayed_last_updated(now)`)
into the actual heartbeat republish path. Before this change,
`publication.rs`'s `heartbeat_tick_inner` decided whether to keep
republishing a session using `SessionRegistry::heartbeat_eligible(key)` — a
boolean the underlying machine only flips on an `apply()`-observed
*transition*, never re-evaluated against elapsed wall-clock time. A session
whose harness went silent kept being republished as live forever.

Added two new `pub(crate)`, pure-read (`&self`, no mutation) methods on
`SessionMachine` (`heartbeat_eligible_now`, `displayed_last_updated`),
delegating straight to `SessionState`'s already-correct now-aware logic —
the only change `machine.rs` was allowed to make. Added two matching `pub`
methods on `SessionRegistry` (`heartbeat_eligible_now`,
`displayed_last_updated`) that delegate per-key, leaving the existing
transition-cached `heartbeat_eligible(key)` and its one real caller
(`commit_publication_inner`) untouched. Rewrote `heartbeat_tick_inner` to
re-derive each due session's real eligibility against `heartbeat_at` on
every tick: still eligible → unchanged normal republish; genuinely expired →
one corrective `PublicationOutput::Snapshot` whose `projection` is the
unmodified cached projection and whose outer `freshness_at` (confirmed via
`adapter_identity::materialize_publication` to be exactly what becomes
`SessionSnapshot::last_updated`) falls back to the rule-5
`last_semantic_change_at` value, followed by `heartbeats.forget(key)` so the
scheduler never revisits it without a new real event.

Diff confined to the contract's owns list: `registry.rs`, `publication.rs`,
`machine.rs` (new `pub(crate)` query methods only — no change to `apply()`,
`attention()`, `AttentionState`, `category()`, or any existing write site),
new test code under `session_state/` (`publication_tests.rs`, a new
`dismissal_regression_tests.rs`, `mod.rs`'s one new `#[cfg(test)]`
declaration).

## Findings

**Correct now:** none.

**Preserve foundation:** the reviewer's one observation — `SessionState::
heartbeat_eligible`'s turn-blocking check gates on `TurnBasis::EventStarted`
while `SessionState::displayed_last_updated`'s blocking check does not
gate on turn basis at all, so a `FirstObservedOpen` turn could in principle
make the two disagree — is pre-existing T01 logic, untouched by this diff
(both method bodies are unmodified; T01b only adds thin wrappers around
them). Not a T01b finding; no action taken.

**Defer with trigger:** none newly filed. `deferred.md` unchanged.

**Reject / informational, not filed:** none beyond the above.

**Contested classifications:** none. The reviewer reported no disagreement
with the contract, the delivery profile, or the Review Frame.

## Evidence

Reviewer independently ran (not restated from the implementer's claim):

- `cargo build -p dashboard` — clean.
- `cargo test -p dashboard --lib` — 658 passed, 0 failed (653 baseline + 5
  new: 4 in `publication_tests.rs`, 1 in `dismissal_regression_tests.rs`).
- `cargo clippy -p dashboard --all-targets -- -D warnings` — clean.
- `cargo fmt --check` — flags pre-existing drift in `claude/mapper.rs`,
  `opencode/mod.rs`, `shell/app.rs:312`; independently confirmed (both by
  the implementer and the reviewer, each via `git stash`) identical on
  branch HEAD with this diff removed. None of the six files this task
  touched appear in that fmt diff. I independently re-ran `git stash` +
  `cargo fmt --check` + `git stash pop` myself and reproduced the same four
  pre-existing failure sites with zero T01b changes present — this is a
  **repo-wide `make fmt` blocker that predates this task**, not introduced
  by it, and outside this task's owns list (one of the four,
  `shell/app.rs`, is explicitly fenced off from editing by the contract's
  Boundaries). Flagged here for whoever next runs the full verification
  gate on this branch — the same class of gap the `health.rs` clippy
  blocker was before commit `cd5da48` fixed it, but this one is `fmt`, not
  `clippy`, and touches three different files.

Both hard constraints independently verified by the reviewer, not inferred
from the diff's own comments:
- **Constraint 1** (no `&mut SessionMachine`, no `last_activity_at` write
  on the republish path): holds, structurally (every function on the path
  keeps `&SessionRegistry`/`&self` signatures) and confirmed against T01's
  existing whole-crate `CLAUDE-T8A` text-scan guard plus an independent
  grep — still exactly two `.last_activity_at = ` write sites crate-wide
  (`machine.rs:652`, `opencode/mapper.rs:869`), both pre-existing, neither
  touched.
- **Constraint 2** (corrective publication's only delta is `last_updated`):
  holds, both by construction (the projection is a clone, never mutated;
  only the outer `PublicationOutput::Snapshot::freshness_at` differs) and by
  a direct test (`corrective_publication_differs_from_its_predecessor_in_
  last_updated_alone`) asserting the whole projection is field-equal and
  only `freshness_at` changes.

Dismissal regression and latency-bound acceptance criteria independently
confirmed to drive the real paths, not proxies: the dismissal test uses
`crate::shell::app::App`'s actual public API and
`crate::adapter_identity::materialize_publication`, observed through real
rendered `TestBackend` output (not a hand-rolled equivalent of the private
`differs_ignoring_last_updated`); the latency test uses the real
`MAX_LIFETIME_MILLIS` (45 min) against the real `shell::window::
DEFAULT_MINUTES` (15 min, `W`), and proves the corrective publication fires
on the very tick expiry is first detected rather than a further
`HEARTBEAT_INTERVAL`/`W` later.

## Verdict

**PASS.** Meets every "Acceptance — done when" bullet in the T01b contract:
real expiry stops republication through the actual `heartbeat_tick` path;
the corrective publication is proven to differ from its predecessor in
`last_updated` alone; the dismissal regression is proven through the real
`shell/app.rs` path; worst-case latency is `max(MAX_LIFETIME, W)` (proven,
not `MAX_LIFETIME + W`); constraint 1 is structurally enforced (compile-time
signatures, not just tested); late-close-after-expiry resumes honest
publication (one assertion, falls out for free from the untouched
`apply()`/`apply_and_publish_inner` path); dead-code annotation hygiene
matches the contract's explicit requirements (removed vs. renamed-and-
retained, listed above); `CONTRACT`/`GUARANTEES`/`EXPECTS`/`DOES NOT`/`KNOWN
LIMITATIONS` blocks in `registry.rs` and `publication.rs` updated in sync
(machine.rs's module doc updated too, though no `CONTRACT` block existed
there requiring it).

`make build && make test && make clippy -- -D warnings` pass repo-wide.
`make fmt` does not pass repo-wide, but the failures are pre-existing,
independently reproduced with this diff removed, and outside this task's
owns list (see Evidence) — not a T01b defect.

Committed: `crates/dashboard/src/session_state/machine.rs`,
`crates/dashboard/src/session_state/registry.rs`,
`crates/dashboard/src/session_state/publication.rs`,
`crates/dashboard/src/session_state/mod.rs`,
`crates/dashboard/src/session_state/publication_tests.rs`,
`crates/dashboard/src/session_state/dismissal_regression_tests.rs`, this
report, and `deferred.md` (unchanged content, staged for consistency with
the owns list, matching T01's own precedent).
