# T04 — gate report

**Task:** Session registry and heartbeat publication (`session_state/registry.rs`, `publication.rs`)
**Reviewer:** independent fresh reviewer agent (`coder`), spawned by runner-t04
**Calibration:** delivery profile version 1 / contract version 1 / Review Frame version 1 — verified explicitly before spawning: the T04 contract file is untracked with no revision history (unlike T02's v1→v2 re-cut), and both the contract and its embedded Review Frame were sealed together by the advisor on 2026-09-08 per PLAN.md's Decomposition table ("Both sealed with Review Frame"). No stale-calibration risk found.
**Skills applied:** `software-design`, `code-quality`, `writing-unit-tests`
**Implementer:** `coder` (default per PLAN.md run config — no escalation)
**Passes:** 2 — pass 1 found one medium (untested `Gone`+failed-sink path) and two low findings (a documentation-argument gap, a non-blocking style nit); the medium and one low were fixed, the style nit was skipped as explicitly non-blocking; pass 2 verified both fixes and found nothing new
**Verdict:** pass

## Acceptance criteria conformance

### AC1. One SessionMachine per admitted key, opaque-key routing, serialized per-session application -- PASS

`SessionRegistry` (registry.rs) keys a `HashMap<SessionKey, MachineEntry>`. `SessionKey`'s tuple field is private to `events.rs` (no `pub`/`pub(crate)`), so `registry.rs` cannot inspect its internals at the type-system level, not merely by convention — confirmed by the reviewer directly.

### AC2. MAX_SESSION_MACHINES = 1024 admission bound -- PASS

Reject-at-capacity never mints a `SessionKey` (minting happens only after the capacity check passes), so a later retry can succeed once a slot frees. `Publication::Gone` frees exactly one slot inside the same `registry.apply()` call. Verified in code and by test (1025th admission rejected without eviction; `Gone` frees a slot; retry succeeds).

### AC3. Only complete Snapshot/Gone-shaped output crosses the boundary; adapter-only fragments etc. never reach a machine -- PASS

At T04's level the boundary is `SessionProjection`/removal advice (not literally `adapter.rs::SessionEvent` — that translation is T05/T06's job, out of this task's scope per the contract). No fragment, stale/replayed input, unsupported-kind, or failed-admission path reaches `SessionMachine::apply`, so none can advance `activity_revision`.

### AC4. Heartbeat policy per §8.6/§6.2 -- PASS

`PublicationShell::publish_event` and `heartbeat_tick` both enqueue before committing publication freshness/`next_due` (traced directly in code by the reviewer, not inferred from doc comments). One scheduler pass emits at most one heartbeat per due session; missed deadlines are never caught up; a terminal removing final eligibility cancels `next_due`. A wait alone never creates eligibility (`SessionState::heartbeat_eligible` in T03's `machine.rs`, reused read-only); a separate open turn/tool still heartbeats — covered by test.

### AC5. Publication returns only a complete generic projection or removal advice -- PASS

`publication.rs` has no layout/dismissal/wire-format knowledge; its output type carries only `SessionProjection`/removal.

### AC6. Sink-enqueue failure stops the runtime without partial output, without a false publication commit, without rolling back already-applied semantic state -- PASS

Both `publish_event` and `heartbeat_tick` short-circuit via `?` on `sink.enqueue` failure before touching `next_due`/freshness state. Registry-side semantic mutation (including `Gone` removal) happens inside `registry.apply()`, strictly before the sink is touched, so it is never rolled back by a later sink failure — including the `SessionEnded`+failing-sink case added in pass 2.

### AC7. §11.2 registry/publication test scenarios -- PASS

1025th admission rejected without eviction and `Gone` frees a slot; heartbeat returns a complete snapshot and emits no canonical event; one scheduler pass emits at most one heartbeat per due session; failed sink enqueue advances neither freshness nor `next_due` and stops the runtime (now including the `SessionEnded` case, added in pass 2); successful enqueue commits both; session end returns `Gone` and the registry actually removes the machine. Reducer-internal rules, adapter wire parsing, and OpenCode name-fragment bounds correctly stayed out of scope.

### AC8. make build && make test && make clippy && make fmt -- PASS

Confirmed clean by both the implementer and the reviewer, independently, after pass 2's fixes.

## Documented judgment calls

The implementer made six judgment calls, traced against T03's `machine.rs` rather than guessed:

1. `admit()` mints `SessionKey`s only after the capacity check passes, so rejection never reserves identity.
2. `registry.apply()` removes the machine on `Publication::Gone` unconditionally, inside the same call — independent of whatever `publication.rs` later does with the sink, which is what makes AC6's non-rollback guarantee hold by construction.
3. **`next_due` scheduling state lives in `publication.rs`, not `machine.rs`.** `SessionMachine::next_heartbeat_due()` only transitions on an eligibility change; it never re-bases on an ordinary republish while still eligible. Design §6.2 requires re-basing on every publication, so this can't live in the already-gated `machine.rs`; `publication.rs` owns concrete `Instant` deadlines and uses the machine's eligibility signal only as a boolean, never its stale deadline value.
4. **No genuine gap in `machine.rs`'s public surface was needed.** `SessionMachine::project()`/`attention()` are private and the contract forbids touching T03's gated file absent a genuine gap. I worked out before implementation started (and the implementer applied, the reviewer independently re-verified against `machine.rs`'s actual reducer code in both passes) that caching the most recent `Publication::Snapshot`'s projection is sound: every reducer path that can flip `heartbeat_eligible()` false→true always sets `semantic_change: true`, and `semantic_change: true` always yields a fresh `Publication::Snapshot` regardless of `EventCause` (`ExternalEvent` always snapshots; `ExternalObservation` snapshots iff changed). So the cache is guaranteed fresh at the moment eligibility begins. This avoided expanding T03's already-gated public surface.
5. `PublicationSink` is a single-method `enqueue` trait, not a two-phase reserve/commit API, because the eventual real sink (`UnboundedSender`) has no distinguishable reserve step separate from `send()`.
6. `heartbeat_tick` stops at the first sink failure within one pass rather than attempting remaining due sessions, since a dead channel means every subsequent send would also fail; a defensive (non-panicking) drop-from-scheduler fallback exists for a due key that turns out ineligible, which the type system can't rule out but the reducer invariants make unreachable in practice.

None of these are contract violations. Judgment call 4 is the most consequential for future tasks: it establishes that heartbeat correctness depends on an invariant proven across `registry.rs` and `machine.rs` jointly, not something either module states independently — worth keeping in mind if `machine.rs`'s reducer paths change in a later task.

## Pass 1 findings and disposition

| # | Severity | Finding | Disposition |
|---|----------|---------|--------------|
| 1 | Medium | No test exercised `PublicationShell::publish_event` with a `SessionEnded` event (`Publication::Gone`) while the sink was failing — a self-declared `registry.rs` CONTRACT guarantee ("removal is never rolled back... even if a later sink-enqueue attempt... fails") was untested | Fixed: `failed_sink_enqueue_on_session_ended_does_not_roll_back_registry_removal` added to `publication_tests.rs`, asserting `!registry.contains(key)` after a failing-sink `SessionEnded` |
| 2 | Low | `registry.rs`'s module doc justified the cached-projection-freshness invariant (which `heartbeat_tick`'s `.expect()` depends on) only for the `ExternalEvent` case; `SessionObserved`'s `ObservedTurn::OpenNow` (an `ExternalObservation`) can also flip eligibility but wasn't covered by the stated argument, even though the conclusion still held | Fixed: doc rewritten to state the general argument (semantic_change ⟹ Snapshot regardless of cause), traced against the specific reducer branches in `machine.rs` |
| 3 | Low | `SessionRegistry::apply` performs two separate `HashMap` lookups where one `&mut` binding held across the match would likely suffice — style only, negligible cost at run scale | Skipped: below depth line, reviewer's own disposition ("not blocking") |

## Pass 2 verification

Both fixes verified correct by the reviewer, independently tracing the new test's assertion against `registry.apply`/`publish_event`'s actual removal-before-enqueue ordering, and the rewritten doc's claim against the specific `machine.rs` branches (`apply_observed_turn`'s `OpenNow`-from-`NoTurn`, `on_turn_started`, `on_tool_started`'s insert path) it now cites. Fresh scan of both changed files found nothing new.

## Deferred

None. No new deferral triggered by this task; all existing `deferred.md` items remain unchanged and none of them fall inside T04's scope.

## Skipped

Finding 3 (double-`HashMap`-lookup style nit in `SessionRegistry::apply`) — non-blocking, negligible at documented scale (~8 ordinary, 1024 hard bound).

## Residuals

None.

## Challenges / contested dispositions

None. The reviewer raised no challenge to the contract or Review Frame; both calibration checks (version match at task start, disposition scheme applied to findings) held without incident.
