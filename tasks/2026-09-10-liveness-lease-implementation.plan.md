# Liveness lease: implementation plan

Implements a design closed after multi-round adversarial review (Claude-side
spike: `/tmp/spike_claude_invariants.py`, 13 proven properties; opencode-side
spike: `/tmp/spike_opencode_lease.py`, 2 proven properties — both throwaway
Python/Hypothesis scripts, not part of the repo, but the authoritative
behavioral reference for this implementation). Read both before touching
code — they encode every edge case this plan's checklist summarizes.

## Problem

`agentgrid` showed Claude/opencode session tiles as "Running" for hours
after the session was actually done. Root cause, confirmed by direct
inspection, not inference:

- `docs/specs/dashboard/overview.md` R3.4 calls the 30s synthetic heartbeat
  a "**bounded**, state-derived lease." `docs/specs/dashboard/claude.md` R17
  says the same mechanism can leave state "fresh **indefinitely**" when a
  terminal (closing) event is dropped, and names "dismiss the tile" as the
  only remedy. **R3.4 declares a bound that was never implemented.**
  `heartbeat_eligible` (`session_state/machine.rs:215-222`) has no
  independent timeout — it's cleared only by a matching `TurnEnded`/
  `ToolFinished`/`SessionEnded`, and `claude.md` R16 documents hook delivery
  as best-effort/lossy by design, so a dropped closing event is expected,
  not exotic.
- Root cause is **shared** across both harnesses, not two separate bugs:
  opencode's own SSE mapper maps `session.tool.*` into the same
  `CanonicalEventKind::ToolStarted`/`ToolFinished` Claude uses
  (`opencode/mapper.rs:1281-1395`), populating the same `open_tools` field
  the shared `heartbeat_tick`/`heartbeat_eligible` machinery reads
  (`opencode/mod.rs:628-651` runs the same heartbeat loop Claude's
  `claude/mod.rs:159` does). A single dropped tool-close event, on either
  harness, is the dominant trigger — tool-close events vastly outnumber
  session-close events.

## Design

The lease does not track truth. It tracks a hypothesis folded over a lossy
event stream, and the only provable properties are about how that
hypothesis degrades, not whether it matches reality.

### Core rules

1. **Tool lease basis = the tool's own start time.** A running tool emits
   no intermediate evidence, so its bound must measure the tool's own age,
   never renewed by anything else.
2. **Turn lease basis = `last_activity_at`, a new field, renewed by ANY
   accepted event** (not just semantic-change ones — see two-field
   split below). This is required: an early version anchored the turn's
   bound to a fixed turn-open time and produced a regression the Claude
   spike's own property test caught immediately — a turn kept alive by
   frequent short tool calls went falsely Stale once the *fixed* creation
   time alone exceeded the bound, even with real activity never stopping.
3. **`MAX_LIFETIME` = 45 minutes**, applied to both tool and turn leases
   (one constant, two different bases — see below for why one number is
   correct here). **This is a labeled estimate, not a derived measurement**
   — real observed tool/turn durations were not recoverable (see
   Evidence below); state this explicitly in the spec, along with what
   would revise it (see "Tracked separately").
4. **Expiry revokes the lease — it must never mutate `open_tools` or
   assert a tool/turn finished.** Two different implementations were
   considered; only one is correct:
   - ~~Remove the tracked entry~~ — rejected. Asserts the tool finished,
     which isn't known, and destroys context for a legitimately
     late-arriving close.
   - **Correct: `heartbeat_eligible` (or its per-entry equivalent) simply
     stops returning true for an expired entry, while the entry's data
     stays in place** for late-match bookkeeping (see tombstones below for
     the complementary fast path). This is the honest-unknown property
     applied at the implementation level: stop vouching, don't manufacture
     a contrary claim.
5. **On revocation, the displayed `last_updated` falls back to
   `last_semantic_change_at`** (the existing field, `machine.rs:202`,
   `366`, `430-431` — already tracks "last genuine semantic change,"
   confirmed to advance on tool completion too, not just tool/turn start —
   `on_tool_finished` at `machine.rs:662-674` returns `ReduceOutcome::changed()`
   whenever a tracked tool is actually removed, and `changed()` sets
   `semantic_change: true`, the sole gate on the field advancing). Without
   this, worst-case latency to a demoted display is `MAX_LIFETIME + W`
   (heartbeat pins `last_updated` to "now" right up until it stops, so R3's
   own 15-minute window has to separately elapse from that frozen-recent
   point). With this fallback, worst-case latency is `max(MAX_LIFETIME, W)`
   — the display becomes honest ("last activity 45m ago") instead of
   misleading, and the two "generous" windows stop compounding.
   - This *can* step `last_updated` backward relative to the tick before
     expiry. Confirmed safe: nothing in the core assumes monotonicity
     (`shell/live.rs:62-82`'s `apply_events` is a plain unconditional
     `HashMap::insert`, no merge/max logic), and the one place that
     specially handles `last_updated`
     (`shell/app.rs:361-367`'s `differs_ignoring_last_updated`) already
     *excludes* it from change-detection — correctly, since a lease
     revocation with nothing else different must not look like new
     activity or un-dismiss a tile (see R7.2 note below).

### The two-field split (do not collapse)

This whole incident happened because ONE field (freshness_at) served two
purposes — "we observed something" and "something happened" — and got
conflated. Do not repeat that.

- **`last_activity_at`** (new field): broad. Renewed by *any accepted
  event* reaching `SessionMachine::apply()` — including an idempotent
  duplicate that returns `ReduceOutcome::unchanged()` (e.g. a re-fired
  `PreToolUse` for an already-open `tool_use_id` with matching facts,
  `on_tool_started` at `machine.rs:600-606`). This is the lease-renewal
  signal: "are we still hearing from this session's pipeline at all."
- **`last_semantic_change_at`** (existing field): narrow. Only advances on
  a genuine `ReduceOutcome::changed()`. This is the display-fallback value
  (rule 5 above) and the existing `Idle` timestamp basis — "when did
  something meaningfully change."

Renewing the turn lease only on `changed()` (the narrow field) was tried
and rejected — it reintroduces the too-eager-to-expire failure a fixed
turn-open-time basis had (see rule 2). Renewing the display value
(`last_updated`'s fallback) on the broad field would make the UI's elapsed
time lie by counting no-op noise as activity. Keep them separate.

### Single write site, no circularity

- `last_activity_at` must be written in exactly one place per harness: for
  Claude, inside `SessionMachine::apply()` (same call site
  `last_semantic_change_at` already updates, `machine.rs:406-431`); for
  opencode, at `Fence::accept_sse`'s success path (`opencode/mapper.rs:821-836`,
  same site `input_watermark` already advances — `accept_sse`'s rejection
  `return None` happens before any state mutation, so a fence-rejected
  frame structurally cannot touch this field once it's added there,
  confirmed by the opencode spike, property 1, 1000 Hypothesis trials).
- **`heartbeat_tick` must never write `last_activity_at`.** State this as
  an explicit code comment at the field's declaration, not just in this
  doc — the real file will have a `heartbeat_tick` sitting nearby that
  looks like a natural call site, and the whole design is void if the
  lease's own renewal signal can be produced by the lease mechanism
  itself (exactly the shape R3.4 declared and R17 admitted).
- Claude's admission gate (`ensure_route`, `claude/mod.rs:263-278`) has no
  sequence-number fence the way opencode's `accept_sse` does — Claude's
  hook wire format carries no `durable.seq` equivalent. A well-formed,
  routable duplicate hook event *will* reach `apply()` and *will* renew
  `last_activity_at`. This is **detectable via `tool_use_id` match, not
  currently excluded, deliberately** — not a structural impossibility to
  fix later; a future defense (if evidence ever shows Claude Code
  re-firing hooks for 45+ minutes) would be duplicate-id-specific
  exclusion, not a switch to narrow-field renewal (which reintroduces rule
  2's regression).

### Tombstones (Claude side)

Unmatched-close residue can arise two ways: a genuinely dropped
`PostToolUse` (R16), or **reordering** — R16 documents up to 8 concurrent
hook connections with no cross-process ordering guarantee, so a
`PostToolUse` can be processed before its own `PreToolUse`. Without a
remedy, a reordered close silently drops as "unbound route" (matches real
`OpenToolBinding` gating) and the later `PreToolUse` opens an entry whose
only possible closer already came and went — it then has to wait out the
full 45-minute lease to self-correct, during which the tile is wrong.

Fix: an unmatched `PostToolUse` creates a short-TTL tombstone keyed by
`tool_use_id` instead of being silently dropped. A later `PreToolUse` with
that id checks the tombstone first and cancels immediately (treated as
real completion evidence) instead of opening a new entry. **TTL = 5
seconds** — two orders of magnitude below `MAX_LIFETIME`, sized against
R16's 500ms per-connection delivery deadline plus realistic queueing skew
(R16: excess connections beyond 8 concurrent wait *for* a slot within that
deadline, so total reorder latency can exceed 500ms — 5s gives generous
margin without ever approaching the long-tail mechanism). An expired
tombstone must be ignored by pure time, same unconditional-expiry rule as
the main lease — no event required to "notice" it expired.
Precondition (verified): `tool_use_id` is the Anthropic API's own
tool-use-block id, generated per invocation, opaque, no realistic reuse
risk within one session's lifetime (`docs/specs/dashboard/claude.md`'s R14
table already treats it as an opaque label).

### GC at turn boundary — hygiene only

A real turn-boundary event (`Stop`/`SessionEnd`/new `UserPromptSubmit`) may
garbage-collect already-expired `open_tools` entries for memory hygiene on
a long-lived session. **This carries no correctness load** — correctness
comes entirely from time-based expiry (rule 4). Do not let GC-on-boundary
become load-bearing; an earlier design that made turn-boundary GC the
*sole* correctness mechanism was rejected because it has the same
structural flaw as the original bug (correctness depending on an event
arriving — a session that goes quiet with an orphan entry and never gets
another turn boundary would veto Idle forever).

**Explicitly rejected**: "a turn-terminal event clears tool residue at any
age, unconditionally." R16's connection-ordering gap means `Stop` can
legitimately race ahead of its own turn's still-in-flight `PostToolUse`
(same mechanism as the tombstone case, different event pair) — this rule
would let a raced `Stop` falsely assert a tool closed. Rejected outright,
not grace-windowed (a window sized on R16's 500ms figure would be "a guess
dressed as a derivation," since 500ms is a per-slot deadline, not a total
latency bound).

### Opencode: expiry triggers a fenced resync, not a degrade

Opencode has a queryable server; on lease expiry it should resync via REST
rather than degrading straight to Stale/Unknown like Claude must. Three
triggers for a detail-refresh resync: (a) initial handshake/reconnect, (b)
a detected sequence gap (**already shipped** —
`opencode/mapper.rs:1176-1180`, `if gap { ...fence.detail(native_id)... }`),
(c) **new**: the silence-timeout condition (lease expired, nothing
renewing it).

**Hard constraint, verified not just asserted**: the new silence trigger
(c) must call the *existing* `begin_detail_refresh`/`begin_detail_refresh_at`
+ `can_commit_detail` pair (`opencode/mapper.rs:1093`, `~658-682`,
`851-865`), never a new ad hoc REST-apply path. Verified (opencode spike,
property 2, 1000 trials): `can_commit_detail` checks
`session.input_watermark == token.input_watermark`, so ANY newer accepted
SSE frame since a token was minted invalidates it automatically — this
protection is generic over *why* a resync was requested, not
trigger-specific, so reusing the existing pair is not just sufficient but
the *only* way to get this property; an ad hoc path would have to
reimplement watermark-checking from scratch to be equally safe. Note this
in a code comment at the trigger's call site — it's the reason the trigger
is structured that way, and a later "simplification" must not unpick it.

Resync must be **authoritative/replacing** for turn state — confirmed
already true: `apply_observed_turn`'s `ClosedNow` branch
(`machine.rs:552-567`) sets `Turn::NoTurn` unconditionally, overwriting
whatever was there. **Not yet true for tool state** — this same function
never touches `open_tools`. Decide and implement: a `ClosedNow` REST
observation should imply "no tools open" and clear `open_tools` for that
session (the REST payload carries no tool detail, so "closed = no tools"
is the only honest interpretation). `OpenNow`'s basis-preservation
(never resetting an already-open turn's basis on resync) must be kept
exactly as-is — it's a precondition for the bound, not incidental:
resetting the basis on every resync would mean the lease clock never
advances and the bound never fires.

### Expiry behavior, both harnesses

Never expire straight to `Idle` — that asserts a fact not in evidence.
Opencode resyncs (above). Claude degrades to `Unknown`/`Stale` — pick
`Stale` if any residue (however expired) exists in `open_tools`/turn,
`Unknown` if nothing was ever legitimately tracked as opened-then-closed
(see the Claude spike's `category()` for the exact three-way split:
`Unknown`/`Running`/`Stale`/`Idle`/`Ended`).

## Spec changes (same change as the code, not a follow-up)

- `docs/specs/dashboard/overview.md` R3.4: state the bound's actual value
  (45 min), label it an estimate, state its revision trigger (see
  "Tracked separately" below), state worst-case latency as
  `max(MAX_LIFETIME, W)`.
- `docs/specs/dashboard/claude.md` R17: remove "may leave such state open
  and fresh indefinitely" and the "dismissing the tile" remedy framing —
  both describe the bug being fixed, not the new behavior.
- Document explicitly: **Stale under an unknown open tool/turn is correct
  behavior, not a bug** — a later reader must not "fix" honest staleness
  into a false Idle.
- Document the two-field split (`last_activity_at` vs
  `last_semantic_change_at`) and why conflating them fails in both
  directions.
- Document Claude's duplicate-event handling as "detectable via id match,
  not currently excluded, deliberately."
- `docs/specs/dashboard/interactions.md` R7.2: a lease revocation must not
  un-dismiss a tile (it's not "the next accepted real event" R7.2 already
  requires for un-dismissal — verified via `shell/app.rs:361-367`/`167-183`,
  both existing consumers of the change-detection signal already do the
  right thing here by construction, not by luck. Worth writing that
  reasoning into the spec/comment, since it's non-obvious enough that a
  later "any state change un-dismisses" edit would be a real regression).
- Sync `CONTRACT`/`GUARANTEES`/`EXPECTS` doc blocks in every touched module
  to the above, per this repo's `CLAUDE.md` convention.

## Verification

Per this repo's `CLAUDE.md`: every `GUARANTEE`/`EXPECTS` violation and
failure behavior gets a test. Treat the two Python spikes as the
behavioral spec to port into Rust tests, not just prose to re-derive from
scratch — they already found and fixed real bugs (see "Evidence" below)
that hand-written tests could plausibly miss again:

- `/tmp/spike_claude_invariants.py` — 13 named proven properties
  (INV1-4, Scenario 1-3, targets 1-9). Read the file; each `PROVEN` print
  statement names one property a Rust test should cover.
- `/tmp/spike_opencode_lease.py` — 2 named proven properties (fence
  rejection never renews the lease; stale resync rejected regardless of
  trigger).

Do not treat a passing existing test suite as evidence the new behavior
works — these are new code paths needing new tests, not just regression
coverage (this repo's `CLAUDE.md`: "Don't stats-pad — new features need
new tests exercising the new code path").

`make build && make test && make clippy && make fmt` must pass before
calling this done.

## Evidence trail (why these specific numbers/decisions, if questioned)

- `MAX_LIFETIME=45min` is a **labeled estimate**, not derived from
  telemetry. An attempt was made to derive it from real observed
  tool/turn durations in `~/.local/state/agentgrid/agentgrid.log` (+
  rotated files) — only 9 tool-call pairs and 2 turn pairs were
  extractable, all from one opencode session over a ~4-minute low-load
  window (tool calls 25-54ms, turns 15-23s) — real data, but capturing
  zero network/subprocess/build-class operations, so it says nothing
  about the tail this bound needs to catch. Explicitly do not re-derive
  from that sample.
- Claude tool/turn durations are **completely unrecoverable today** — the
  installed hook helper (`/Users/ajeesh/.local/bin/agentgrid`, confirmed
  built 2026-09-08 14:23) predates `logging/mod.rs` (added to the repo
  2026-09-09 12:44) by ~22 hours, so it has never logged a single Claude
  ingress event. `make install` fixes this specific symptom immediately
  (rebuild + reinstall) but is separate from this task.
- The original screenshot's specific incident (a session directly
  observed with non-empty `open_tools` and no open turn) was **not**
  independently confirmed before this plan was written — an attempt was
  made (screen-reading the live TUI, `pid 16478`, failed: it runs on
  `ttys015`, outside any `cmux`-managed surface, so no automated
  screen-read was possible). The design is justified independently of
  this observation (R3.4/R17's contradiction is provable by inspection
  alone), but when reporting this fix, say "fixes a defect that produces
  exactly this symptom" — do not claim it's confirmed to be what happened
  in the screenshot unless that observation is separately obtained (e.g.
  via a temporary debug-dump of a live session's `open_tools`/turn
  state/`heartbeat_eligible`, not yet built).

## Tracked separately — do not fold into this task

- `session_id`/`session_key` on `state_transition` log records
  (`logging/mod.rs`, `session_state/registry.rs`, `logging/DESIGN.md`,
  `logging/mod_tests.rs`) — already implemented and tested in an earlier
  session, currently **uncommitted** in the working tree. Commit this
  separately, first, before starting the work above (unrelated, already
  done, just needs to land).
- Claude receive-path tracing gap: `claude/mod.rs`/`claude/listener.rs`'s
  `log_category()` writes to stderr via `eprintln!` instead of Tier A
  logging, and the receive loop never opens a span the way
  `opencode/mod.rs:435-458`'s `handle_sse_frame` does — being fixed by
  another session (`opencode-mcp-b1`) in parallel. **This is a
  prerequisite for ever re-deriving `MAX_LIFETIME` from real Claude
  telemetry** — note that dependency when it lands.
- `publish_output`'s sweep-driven transition loop
  (`opencode/mapper.rs:971+`) has zero span coverage for
  `run_reconcile_sweep`-originated transitions — named follow-up ("A2"),
  tracked by `opencode-mcp-b1`, not blocking this task.
- `make install` to pick up the rebuilt hook helper — an operational
  step, not a code change, do whenever convenient.
