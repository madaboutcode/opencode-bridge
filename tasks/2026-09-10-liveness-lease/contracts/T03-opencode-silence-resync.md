# T03 — Opencode silence-timeout resync + turn-state honesty (M3)

**Contract version** — 2 (amended 2026-09-10, advisor ruling on pass-1
escalation, `gates/T03-report.md`). **Changelog from v1:** owns list
expanded to include `run_heartbeat_loop`'s consumption of
`HeartbeatTickOutcome.detail_refreshes` in `crates/dashboard/src/opencode/
mod.rs` (bounded: wiring this one consumer only — see amended owns list
below); a behavioral acceptance item added, requiring the trigger's result
to reach a real REST call through the production `run_heartbeat_loop` path,
not merely through `heartbeat_tick` called directly; hard constraint 4's
closure is reopened pending re-verification through the real path; a new
hard constraint 6 addresses the `latest_detail` reset gap found alongside
the consumer gap. Review Frame amended in place (see below) — a populated
field nobody reads is not a delivered trigger.

**Answer to the pass-1 escalation's blocking question (established before
this v2 was written, so the fix is scoped, not open-ended):** an existing
test, `stale_detail_response_cannot_close_newer_live_turn`
(`opencode/mod_tests.rs:182`), already proves the *SSE-frame* path —
`map_sse_fragment`'s `detail_refreshes` output, consumed by
`handle_sse_frame_inner`'s loop (`mod.rs:504-508`) — reaches a real REST
call through the real production entry point, verified against a live local
HTTP fixture, not merely by calling `map_sse_fragment` directly. That test
exercises this loop on an already-admitted route (`admit_route` is called
first, so the `!known` handshake branch does not fire), so it is
`detail_refreshes`'s general consumer path — shared by the gap trigger —
that is proven, not the separate `!known` handshake call site specifically.
**So the bar exists and this is "match the existing bar," not "establish a
bar that does not exist yet."** What's missing is narrower than that bar:
T03's silence trigger reports through a *different* outcome type —
`HeartbeatTickOutcome` (from `heartbeat_tick`), not `map_sse_fragment`'s
output — because no heartbeat-triggered resync existed before T03, so
`heartbeat_tick`'s outcome never needed a REST-triggering consumer. The fix
is the same shape as the existing one: `run_heartbeat_loop` needs a loop
over `detail_refreshes` that calls `fetch_and_commit_detail`, mirroring
`handle_sse_frame_inner`'s loop at `mod.rs:504-508`, not a run-loop
restructure — the escalation's escape hatch does not apply.

**Context** — goal: give opencode sessions the same liveness honesty Claude
now has, using opencode's actual advantage (a queryable server) instead of
degrading to `Stale`/`Unknown` the way Claude must. Three parts: (1) wire a
third resync trigger — silence timeout — into the *existing*
`begin_detail_refresh`/`can_commit_detail` pair (`mapper.rs:1131-1145,889`),
alongside the two already-shipped triggers (initial handshake, sequence
gap — `mapper.rs:1215-1218`); (2) make `ObservedTurn::ClosedNow`
(`machine.rs:813-828`) clear `open_tools`, since it currently only resets
`self.state.turn` and never touches tool residue, leaving stale tool entries
behind a session the server has just confirmed closed; (3) confirm (by test,
not assumption) that `ObservedTurn::OpenNow`'s basis-preservation
(`machine.rs:804-812`, `Turn::OpenTurn{..} => false` — already a no-op on an
already-open turn) survives unchanged, since it is a precondition for the
lease bound ever firing at all (resetting the basis on every resync would
mean the clock never advances) · who uses it: every opencode session tile's
liveness honesty and turn/tool residue accuracy · scale: local in-process
state, no external dependents · criticality: high for parts 1 and 2 (an
opencode session can otherwise sit with stale residue or a silently-frozen
badge indefinitely); confirmation-only, lower ceremony for part 3 (already
correct, T01's own gate independently verified it structurally).

**Delivery profile** — `tasks/2026-09-10-liveness-lease/delivery-profile.md`
version 4. Non-negotiable carried forward: the silence trigger must use the
*existing* `begin_detail_refresh`/`can_commit_detail` pair, never an ad hoc
REST-apply path — this is not a style preference, it's the only way to
inherit `can_commit_detail`'s watermark-fencing property (OC-P2, 1000-trial
spike-proven: ANY newer accepted SSE frame since a token was minted
invalidates it, generic over *why* the resync was requested). An ad hoc path
would have to reimplement that fencing from scratch to be equally safe.

**Boundaries** — owns: `crates/dashboard/src/opencode/mapper.rs` (the new
silence-timeout trigger inside/alongside `heartbeat_tick`/`heartbeat_tick_with`,
`mapper.rs:1081-1100` — detecting an opencode session whose `LivenessBasis`
category (T01c's shared function, `crate::snapshot::LivenessBasis::category`)
is no longer `Running`, not already holding an uncommitted detail token, and
firing `begin_detail_refresh`/`begin_detail_refresh_at`); `crates/dashboard/
src/session_state/machine.rs`'s `apply_observed_turn` (`ClosedNow` branch
only — clear `open_tools`; `OpenNow` branch is confirmation-only, no edit
expected unless the confirming test finds otherwise, in which case stop and
report rather than "fixing" a rule 5 precondition unilaterally); new/extended
test code under `opencode/` and `session_state/`. `CONTRACT`/`GUARANTEES`/
`EXPECTS` blocks for both touched modules. **v2 addition:**
`crates/dashboard/src/opencode/mod.rs`'s `run_heartbeat_loop`
(`mod.rs:626-...`) — bounded to consuming `HeartbeatTickOutcome.
detail_refreshes` the same shape `handle_sse_frame_inner`'s existing loop
does (`mod.rs:504-508`, `for refresh in &detail_refreshes { fetch_and_
commit_detail(...) }`); no other edit to `run_heartbeat_loop` or to any
other function in `mod.rs` is in scope. If matching that shape turns out to
require restructuring `run_heartbeat_loop` itself rather than adding an
equivalent consumption loop, stop and report — per the escalation's escape
hatch — rather than resolving a design question inside this pass. Must not
touch: `docs/specs/` (M4), `claude/mod.rs`, `claude/listener.rs`,
`session_state/registry.rs`, `session_state/publication.rs`,
`shell/reclassify.rs`, `snapshot.rs` (T01c's shared `LivenessBasis` is
consumed here, not modified), `mosaic/*`.

**Hard constraints**
1. **Reuse, don't reimplement.** The silence trigger calls
   `begin_detail_refresh`/`begin_detail_refresh_at` exactly as the existing
   two triggers do — no new REST-apply path, no new fencing mechanism. Add
   the code comment PLAN.md/`decisions.md` already require at the trigger's
   call site: it is what keeps M1's receipt-time lease basis at `accept_sse`
   safe (opencode's `last_activity_at` write site uses local receipt time by
   necessity, per `decisions.md`'s "opencode receipt-time lease basis"
   entry — this resync is the mechanism that makes that basis's lateness
   benign rather than a silent staleness assertion), and a future
   simplification of the resync path must not unpick it silently.
2. **`ClosedNow` clearing `open_tools` must not touch turn state beyond what
   it already does** (`self.state.turn = Turn::NoTurn`, `terminal_attention`
   update) — the REST payload carries no tool detail, so "closed = no tools
   open" is the only honest interpretation (source design), but this is
   additive to the existing branch, not a rewrite of it. **This is not a
   rule-4 violation** ("expiry must never mutate `open_tools`") — `ClosedNow`
   is authoritative server evidence of a real close, not a time-based expiry
   judgment; rule 4 governs what the *lease* may do on its own, not what a
   confirmed observation may do. A reviewer should not flag this as
   mutating-on-expiry; it is mutating-on-evidence.
3. **Resync-repetition bound (advisor-directed, 2026-09-10 — genuinely
   unspecified by the source design, not a second-guess of it).** Trace: a
   session's lease expires, the silence trigger fires a resync, the server
   answers `OpenNow` (still open), `OpenNow` correctly preserves the existing
   basis (precondition 3 above) — so the session's category is still
   non-`Running` at the next heartbeat tick, which would fire another
   resync, indefinitely, every tick, for as long as that session stays open.
   Small cost on a local server, but "small and forever, unbounded, and
   invisible" is still a decision, not something to leave emergent.
   **Chosen shape:** at most one silence-timeout-triggered resync per expiry
   episode. Track per-session (mapper-side state, analogous to the existing
   heartbeat scheduler's own per-session bookkeeping — not `session_state`):
   set when the silence trigger fires; cleared when a new accepted SSE frame
   reaches `accept_sse` for that session (any accepted frame, not only a
   semantically-changing one). Reusing "a new accepted frame arrived" as the
   re-arm signal is not incidental — an accepted frame already renews
   `last_activity_at` (T01's OC-P1 write site) and already invalidates any
   outstanding detail token via `can_commit_detail`'s own watermark check
   (OC-P2), so it is already, structurally, the boundary of "a new episode"
   — no new judgment is introduced, the existing fencing property is reused
   as the re-arm condition too. **Acceptance item:** a test proving a
   session whose lease stays expired across multiple heartbeat ticks with no
   new accepted frame in between triggers exactly one resync, not one per
   tick; and a session that receives a new accepted frame after a resync
   (even a non-semantic one) can trigger a fresh resync if it later expires
   again.
4. **`FirstObservedOpen` acceptance item (advisor-directed, carried from
   T01b's report via `decisions.md` "T01b preserve-foundation disposition
   reclassified," refined post-T01c):** `SessionState::heartbeat_eligible`
   (`machine.rs:350-358`) deliberately excludes a `TurnBasis::
   FirstObservedOpen` turn from its turn-blocking condition (only
   `EventStarted` turns count; a `FirstObservedOpen` turn can only keep
   `heartbeat_eligible` true via `blocking_tool_exists`) — `FirstObservedOpen`
   only arises from opencode's REST observation (`machine.rs:807-809`), so
   this is reachable only here. `LivenessBasis::category`
   (`snapshot.rs`, T01c) makes no such distinction — `blocking_turn` blocks
   identically regardless of `TurnBasis` variant. Traced for this contract:
   the display-honesty guarantee is **not** at risk — `shell::reclassify`
   (T01c) demotes the *badge* every render frame directly from the stored
   `LivenessBasis`, independent of the heartbeat scheduler entirely. What
   **is** at risk: a `FirstObservedOpen` turn with no open tools never makes
   `heartbeat_eligible` true via the turn condition, so `next_heartbeat_due`
   may never get set for it (`machine.rs:660-664`'s transition-triggered
   scheduling), meaning T01b's corrective-`last_updated` republish
   (`publication.rs`'s `heartbeat_tick_inner`) may never fire for such a
   session even after its lease genuinely expires — `last_updated` could
   stay stuck at a stale value, and R3.4's `max(MAX_LIFETIME, W)`
   screen-presence bound (which depends on `last_updated` aging past `W`)
   may not hold for this specific, opencode-only class of session.
   **Acceptance item:** a Rust test proving either (a) a `FirstObservedOpen`
   turn with no open tools, once past `MAX_LIFETIME`, still eventually
   causes a corrective `last_updated` publication through the real
   `heartbeat_tick` path (if the silence-timeout resync trigger this
   contract adds incidentally closes the gap — check this first, since a
   resync fires independent of `heartbeat_eligible` and may already solve
   it), or (b) if it does not, this is filed as a `decisions.md` entry
   naming the gap precisely (not silently accepted) and a promotion trigger
   in `deferred.md` — not fixed unilaterally by touching `heartbeat_eligible`
   itself, which is out of this contract's boundary (`session_state/
   registry.rs`/`publication.rs` fenced off above).
5. **`OpenNow`/`idle_via_event` gap, pinned by a test, not fixed
   (advisor-directed, carried from T01c's M1 sign-off, 2026-09-10).**
   `apply_observed_turn`'s `OpenNow` branch (`machine.rs:804-812`) never
   resets `idle_via_event` (only `on_turn_started`/`on_tool_started`'s
   genuine-new-open branches do) — a pre-existing gap, noted in `machine.rs`'s
   module doc since T01, that T01c made display-reachable for the first time
   (a `FirstObservedOpen` turn that inherits a stale `idle_via_event=true`
   renders `Idle` instead of `Stale`-collapsed-to-`Idle` once its lease
   expires — same rendered outcome either way under the Stale=Idle decision,
   so not itself a new defect). `OpenNow` is opencode's REST path, so this
   task is the one standing next to it. **Not this task's job to fix** — add
   a `deferred.md` entry with a promotion trigger (any future task wiring a
   harness-specific degrade path that would surface this distinction), and
   a Rust test asserting current `OpenNow` + `idle_via_event` behavior
   exactly as it stands today, so the gap is pinned by a test rather than
   living only in a code comment with no named owner (the exact vague-
   ownership shape that reopened M1 once already).
6. **(v2) `run_heartbeat_loop` must consume `HeartbeatTickOutcome.
   detail_refreshes`.** Mirror `handle_sse_frame_inner`'s existing loop
   (`mod.rs:504-508`) — for each refresh, call `fetch_and_commit_detail`.
   **Acceptance item:** a test in the shape of the existing
   `stale_detail_response_cannot_close_newer_live_turn`
   (`mod_tests.rs:182`) — driving the real `run_heartbeat_loop` (or the
   smallest real entry point that owns this consumption) against a live
   local HTTP fixture, proving a silence-triggered resync issues an actual
   REST call in production, not merely that `heartbeat_tick` returns a
   populated `detail_refreshes`.
7. **(v2, sharpened by advisor after v2 was first drafted) `latest_detail`
   must be cleared on every outcome — success, failure, or timeout — not
   only on a response that arrives.** This is this run's own defect,
   reintroduced: `heartbeat_eligible` was the same shape (set on one path,
   cleared only by a matching close event R16 documents as best-effort), and
   this run exists to fix that class of bug. "Wire the consumer so the
   response arrives" (constraint 6) closes only the never-issued case; once
   the request is issued, a server error or timeout latches `latest_detail`
   exactly as permanently, by a different route. Treat this as a
   correctness finding, not robustness polish. **Acceptance item:** a test
   proving `latest_detail` clears (directly, or via a bound this task adds)
   on a failed/timed-out silence-triggered detail response, not only a
   successful one.
   **Shared-gate check, resolved by direct inspection before assigning this
   fix (record the citation in the fix's test/comment, re-confirm by test):**
   does a stuck `latest_detail` suppress the handshake or gap triggers too?
   Both would have to gate on it for that to be true. Traced: they don't —
   the handshake/gap/quarantine/turn-boundary triggers all call
   `SessionFence::detail` (`mapper.rs:743-771` pre-T03), which unconditionally
   mints a new token and overwrites `latest_detail` with no prior-value
   check. Only `silence_timeout_resyncs`'s own filter
   (`session.latest_detail.is_none()`, `mapper.rs:1199`) gates on it — a
   self-imposed throttle unique to the new trigger, not shared
   infrastructure. **So this is bounded to the new path, not a live
   regression** — a stuck `latest_detail` only ever blocks a *future
   silence-timeout* resync for that session; the two triggers that work
   today are unaffected and do not need to be reverified for this. Confirm
   this by a test asserting a handshake/gap-triggered refresh still fires
   for a session whose `latest_detail` is stuck from a prior silence
   episode, alongside the fix for this constraint's main acceptance item.
   **Does not reduce this constraint's main requirement (advisor, cuts both
   ways):** since `SessionFence::detail` overwrites `latest_detail`
   unconditionally, a later handshake/gap resync incidentally clears a
   stuck token — so the lock is not permanent in practice, only until some
   *other* trigger happens to fire. That mitigation is real and irrelevant
   at exactly the moment it would matter: a session gone silent enough to
   need the silence trigger, by definition, has nothing else arriving to
   incidentally clear it. State this explicitly in the gate report — "it
   self-corrects on the next gap resync" is not grounds to relax the
   failure/timeout clear requirement above.

**Conventions** — `make build && make test && make clippy -- -D warnings &&
make fmt` (repo `CLAUDE.md`; `make fmt`'s pre-existing repo-wide gap,
documented since T01b, is not this task's blocker). "Don't stats-pad." "Core
never sees raw harness wire format" does not apply the other direction here
— `mapper.rs` is opencode-specific by design and may branch on opencode wire
shapes freely; it must not, however, duplicate `LivenessBasis::category`'s
judgment logic — call the shared function, don't hand-roll a second
expiry check (same class of finding T01c's whole design exists to prevent).
Keep `CONTRACT`/`GUARANTEES`/`EXPECTS` blocks in both touched modules in
sync.

**Skills to read and apply** — `code-quality`, `writing-unit-tests`.

**Acceptance — done when**
- A session whose `LivenessBasis` category is no longer `Running` (lease
  expired) and has no detail refresh already in flight triggers a REST
  detail resync via the existing `begin_detail_refresh`/`can_commit_detail`
  pair — demonstrated through the real `heartbeat_tick` path, not by calling
  the trigger function directly.
- The trigger's call site carries the required code comment (hard
  constraint 1).
- OC-P2 (per `spike-properties.md`) has a Rust test exercising this new
  trigger specifically, confirming the fencing property (`can_commit_detail`
  rejects a token superseded by any newer accepted SSE frame, or a second
  `begin_detail_refresh` call) holds for the silence-timeout trigger
  identically to the other two — not re-proving OC-P2 in the abstract, but
  proving this trigger is one more instance of it, not an exception.
- `ObservedTurn::ClosedNow` clears `open_tools` for the target session —
  demonstrated by a test with residual open tools present before a
  `ClosedNow` observation and confirmed empty after.
- `ObservedTurn::OpenNow`'s basis-preservation is confirmed unchanged by a
  dedicated test (an already-open turn's basis survives a second `OpenNow`
  observation) — not just re-reading the existing code and asserting it's
  fine.
- Hard constraint 3's resync-repetition bound holds — one resync per expiry
  episode, re-armed by a new accepted frame, proven by the test named there.
- Hard constraint 4's `FirstObservedOpen` acceptance item is resolved one of
  the two named ways — not left unaddressed. **(v2) Reopened:** the v1 pass's
  `decisions.md` closure cited a test that simulates the REST round trip
  constraint 6 shows never actually occurred in production; re-verify
  through the real `run_heartbeat_loop` path once constraint 6 is fixed, and
  only then re-close (a)/(b) — it may close honestly now, but the old
  citation does not carry over.
- (v2) Hard constraint 6's production-consumer test passes, and hard
  constraint 7's `latest_detail` release path is confirmed by test.
- Hard constraint 5's `OpenNow`/`idle_via_event` gap is pinned by a test and
  filed to `deferred.md` with a promotion trigger — not fixed, not left as
  only a code comment.
- `CONTRACT`/`GUARANTEES`/`EXPECTS` blocks in `mapper.rs` and `machine.rs`
  reflect all of the above.
- `make build && make test && make clippy -- -D warnings` pass repo-wide.

**Gate** — report-only (refine-loop): touches a shared-core-adjacent
mechanism (opencode's own write path plus a `session_state/machine.rs`
branch shared with Claude's turn model), high criticality for parts 1-2.

**Dependencies** — M1 complete and signed off, 2026-09-10 (T01 `71e8f28`,
T01b `f3e0d0a`, T01c `40a1d97` — `6c04ac2` is Residual 1's standalone
`publication.rs` fix, landed separately, not part of T01c itself).

## Review Frame

**Context** — Gives opencode sessions liveness honesty by asking the server
instead of degrading. Third resync trigger, `ClosedNow` clearing tool
residue, `OpenNow` basis-preservation confirmed.

**Expectations** — The silence trigger calls the existing
`begin_detail_refresh`/`can_commit_detail` pair **and its result reaches a
production consumer that actually issues the REST fetch** — a populated field
nobody reads is not a delivered trigger. No second expiry judgment —
`LivenessBasis::category` is called, never hand-rolled. Resync repetition is
bounded by an explicit rule. `OpenNow` unchanged.

**Depth** — An ad hoc REST-apply path, or any duplicated expiry check, is a
correctness finding. `latest_detail` must have a guaranteed clear path on
every outcome including failure — a latch released only by an event that may
never arrive is this run's own defect, reintroduced. `ClosedNow` clearing
`open_tools` is server evidence, not expiry — it does not violate rule 4; do
not flag it. Verify OC-P2 is proven for this trigger specifically, not
restated in the abstract.
