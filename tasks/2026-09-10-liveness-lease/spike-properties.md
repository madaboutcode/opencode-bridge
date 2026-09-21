# Spike properties inventory

Source of truth for this document: direct reading of
`spikes/spike_claude_invariants.py` and `spikes/spike_opencode_lease.py`
(full files), the source design
(`tasks/2026-09-10-liveness-lease-implementation.plan.md`), and
`tasks/2026-09-10-liveness-lease/PLAN.md`'s Milestones section. Every
property below is grounded in an actual `PROVEN` print statement, an
actual test/demo function, or explicitly marked as *not* spike-proven when
that is what the file shows.

## Headline counts

| | `PROVEN` print statements (grep) | Distinct properties actually established |
|---|---|---|
| Claude spike | 12 | **18** |
| Opencode spike | 5 | **2** |

The source plan's Verification section claims:

> `/tmp/spike_claude_invariants.py` — 13 named proven properties
> (INV1-4, Scenario 1-3, targets 1-9). Read the file; each `PROVEN` print
> statement names one property a Rust test should cover.
> `/tmp/spike_opencode_lease.py` — 2 named proven properties (fence
> rejection never renews the lease; stale resync rejected regardless of
> trigger).

Neither the plan's "13" nor the earlier grep's "12" is the count to carry
forward for Claude: **18** distinct properties are actually proven, because
several `PROVEN` statements bundle more than one distinct assertion under
one print call (see per-property tables below). The plan's claim "each
`PROVEN` print statement names one property" does not hold — that is the
root cause of both the 12-vs-13 grep mismatch and the 12-vs-18 mismatch
found here. For opencode, the plan's "2" is correct once statements are
properly unbundled (5 `PROVEN` prints cover only 2 distinct properties,
each proven more than once).

---

## Claude spike properties (`spikes/spike_claude_invariants.py`)

| id | behavioral assertion (plain English) | milestone | plan's own wording (quoted) |
|---|---|---|---|
| CLAUDE-INV1 | Once a turn or tool has been open longer than `MAX_LIFETIME` with no further events, category must not report Running — the bound actually expires; nothing holds a session Running forever on residual state alone. | M1 | Verification section: "13 named proven properties (INV1-4, ...)". No INV-by-INV prose elsewhere in the plan. |
| CLAUDE-INV2 | After the lease expires, the reported category honestly reflects the evidence — Stale if a turn/tool is still recorded open (however expired), Idle if an idle-marking event actually occurred, Unknown if nothing was ever legitimately opened — never a claim stronger than the evidence supports. | M1 | Same Verification-section reference. Thematically matches rule 4: "Expiry revokes the lease — it must never mutate `open_tools` or assert a tool/turn finished... this is the honest-unknown property applied at the implementation level: stop vouching, don't manufacture a contrary claim." |
| CLAUDE-INV3 | A freshly constructed model with zero events applied reports Unknown at any query time, immediately and for all future times. | M1 | Same Verification-section reference. |
| CLAUDE-INV4 | For a turn that keeps receiving tool start/stop pairs at gaps below `MAX_LIFETIME`, category stays Running continuously — the lease never falsely expires while genuine activity keeps arriving inside the bound. | M1 | Rule 2: "an early version anchored the turn's bound to a fixed turn-open time and produced a regression the Claude spike's own property test caught immediately — a turn kept alive by frequent short tool calls went falsely Stale once the *fixed* creation time alone exceeded the bound, even with real activity never stopping." |
| CLAUDE-INV5 | Across arbitrary adversarial event sequences (duplicates, tool-id reuse across 3 ids, gaps that cross `MAX_LIFETIME` in either direction), category correctly reflects Running/Idle/Stale/Unknown/Ended at every future query time, and once idle-eligible with nothing blocking, the session can never be permanently prevented from reporting Idle by time alone. | M1 | **Plan never names INV5** — see mismatch list below. |
| CLAUDE-SCN1 | An orphaned open tool with no matching close ages into Stale by wall-clock time alone (no event needed to notice it); a subsequent healthy turn still reaches Idle correctly while the stale orphan remains recorded, unremoved. | M1 | Rule 4 (honest-unknown, no mutation on expiry) + design history note (v3's event-triggered GC "rejected"). |
| CLAUDE-SCN2 | An unmatched `PostToolUse` (its `PreToolUse` never arrives) likewise ages into Stale purely by elapsed time; a subsequent healthy turn still reaches Idle correctly. | M1 | Same as SCN1. |
| CLAUDE-SCN3 | If a `Stop` is processed before its own turn's still-in-flight `PostToolUse` arrives, category must keep reporting Running (the still-open tool vetoes Idle) until the `PostToolUse` actually arrives, then correctly transitions to Idle — a raced `Stop` must never prematurely clear a still-fresh tool's veto. | M1 (see note) | GC-at-turn-boundary section: "**Explicitly rejected**: 'a turn-terminal event clears tool residue at any age, unconditionally.' R16's connection-ordering gap means `Stop` can legitimately race ahead of its own turn's still-in-flight `PostToolUse`... this rule would let a raced `Stop` falsely assert a tool closed." Note: expressed via Claude event names, but the mechanism under test (`_blocking_tool_exists` vetoing Idle regardless of turn state) is the shared open-tools lease machinery M1 owns, not a Claude-only code path — classified M1, not M2, despite living in the Claude-vocabulary spike file. |
| CLAUDE-T2 | An 8-hour real-time gap with zero events reads Stale on "wake" once past `MAX_LIFETIME`, no wake-triggering event required; the same session still correctly reads Running at any point before the gap exceeds the bound. | M1 | Docstring item 3: "Wall-clock sleep gap (a single large no-event gap, explicitly named rather than left implicit in the random-gap generators)." |
| CLAUDE-T3 | The timestamp stored and aged for a lease entry is always the event's own timestamp, never the time the code happened to call `apply()` — a tool-start truly at t=10, whose delivery/processing is delayed to ~t=500, is correctly judged Stale by t=920; a rejected processing-time-basis alternative would have shown the same entry as still fresh (420s old) at the same query time. | M1 | Docstring item 1 + Single-write-site section: "R14 (claude.md) says every envelope carries `received_at`... distinct from whenever the long-running TUI process's receive loop actually gets around to calling apply()... This model always used the event's own passed timestamp as the entry's basis." |
| CLAUDE-T4 | If a `PostToolUse` for a tool id arrives before its own `PreToolUse` (recorded as a tombstone), a `PreToolUse` for that same id arriving within `TOMBSTONE_TTL` (5s) of the tombstone is treated as evidence the pair already completed — no new entry opens, and the tombstone is consumed. | M2 | Tombstones section: "Fix: an unmatched `PostToolUse` creates a short-TTL tombstone keyed by `tool_use_id` instead of being silently dropped. A later `PreToolUse` with that id checks the tombstone first and cancels immediately (treated as real completion evidence)... **TTL = 5 seconds**." |
| CLAUDE-T5 | A tombstone older than `TOMBSTONE_TTL` when a same-id `PreToolUse` later arrives does not cancel that open — the open proceeds normally; tombstone expiry, like the main lease, needs no event to "notice" it has expired. | M2 | Tombstones section: "An expired tombstone must be ignored by pure time, same unconditional-expiry rule as the main lease — no event required to 'notice' it expired." |
| CLAUDE-TDUP | A `PostToolUse` for an already-closed tool id (or a redelivered duplicate close) never reopens or leaves residue in `open_tools`; it is treated as any other unbound close (may create a fresh tombstone), but closed state is untouched and category is unaffected. | M2 | **Not separately named anywhere in the plan** — bundled inside the spike's own "targets 4/5" `PROVEN` print, but is neither target 4 nor target 5 by the file's own docstring (which defines 4/5 as "tombstones"). See mismatch list. |
| CLAUDE-T5B | *(not spike-proven — see below)* | M2 | Tombstones section: "Precondition (verified): `tool_use_id` is the Anthropic API's own tool-use-block id, generated per invocation, opaque, no realistic reuse risk within one session's lifetime." |
| CLAUDE-T6 | Constructing a brand-new model (crash/restart) after any prior event sequence reports Unknown immediately, with `open_tools` and `tombstones` both empty and structurally distinct from the prior instance's collections — no state leaks across a restart. | M1 | Not quoted elsewhere in the plan body by this name; matches general "no disk state" / clean-restart framing in repo `CLAUDE.md` conventions, not the design plan's own prose. |
| CLAUDE-T7 | While the lease blocks (Running), the displayed "last updated" value is the heartbeat-driven timestamp; the instant the lease expires, it falls back to the last genuine semantic-change timestamp instead of staying frozen — this can step backward across the expiry boundary, correctly. | M1 | Rule 5, quoted at length: "On revocation, the displayed `last_updated` falls back to `last_semantic_change_at`... Without this, worst-case latency to a demoted display is `MAX_LIFETIME + W`... With this fallback, worst-case latency is `max(MAX_LIFETIME, W)`... This *can* step `last_updated` backward relative to the tick before expiry. Confirmed safe..." |
| CLAUDE-T8A | A static scan of the source finds exactly one assignment site for `last_activity_at`, and it is inside `apply()`. | M1 | Single-write-site section: "`last_activity_at` must be written in exactly one place per harness: for Claude, inside `SessionMachine::apply()`... **`heartbeat_tick` must never write `last_activity_at`.**" |
| CLAUDE-T8B | Repeatedly calling the read-only methods at many advancing future times, with no further `apply()` calls, never changes the stored `last_activity_at`. | M1 | Same Single-write-site section. |
| CLAUDE-T9 | A duplicate/idempotent event (e.g. a second `PreToolUse` for an already-open id) still renews `last_activity_at` (real pipeline evidence) but does not renew `last_semantic_change_at` and does not restart that tool's own lease clock. | M1 | The two-field split section: "`last_activity_at`... Renewed by *any accepted event* reaching `SessionMachine::apply()` — including an idempotent duplicate that returns `ReduceOutcome::unchanged()`... `last_semantic_change_at`... Only advances on a genuine `ReduceOutcome::changed()`." |
| CLAUDE-T7-REGR | *(not a new property — see below)* | — | n/a |

### Not spike-proven (listed, not counted as proven)

- **CLAUDE-T5B — tool_id reuse is not a credible cross-talk risk.** The
  spike's closing commentary (end of `__main__`, not inside any `PROVEN`
  print, not gated by any `assert` or Hypothesis test) states: "The
  remaining risk is external: Claude's `tool_use_id` values are
  server-generated, high-entropy, not session-scoped counters
  (`claude/hook.rs` models them as opaque length-bounded labels with no
  uniqueness check) — realistic reuse within one session's lifetime is not
  a credible risk given the ID generator's actual entropy, **but this is an
  assumption about an external system, not something this codebase
  enforces or could enforce.**" This is prose, not a proven property — the
  spike file itself says so explicitly.

### Not a new property (bundled under a `PROVEN` print, but re-verifies an existing one)

- **CLAUDE-T7-REGR.** `test_target7_does_not_break_inv1_through_4` re-runs
  INV1/INV2/INV4's own event generator and re-asserts their existing
  Category-level outcomes, plus "last_semantic_change_at is never None once
  observed." It is a regression guard confirming target 7's addition didn't
  change INV1/INV2/INV4's behavior — not a new behavioral property in its
  own right. Folded into the "Target 7 ... PROVEN" print statement.

---

## Opencode spike properties (`spikes/spike_opencode_lease.py`)

| id | behavioral assertion (plain English) | milestone | plan's own wording (quoted) |
|---|---|---|---|
| OC-P1 | For any sequence of `accept_sse` calls (including negative, duplicate, regressed sequence numbers, and calls against an unadmitted session id), every rejected call leaves `last_activity_at`, `input_watermark`, and `source_seq` completely unchanged; every accepted call sets `last_activity_at` to exactly its own `now` and strictly advances `input_watermark`. | **M1** (see note) | Single-write-site section: "for opencode, at `Fence::accept_sse`'s success path (`opencode/mapper.rs:821-836`, same site `input_watermark` already advances — `accept_sse`'s rejection `return None` happens before any state mutation, so a fence-rejected frame structurally cannot touch this field once it's added there, confirmed by the opencode spike, property 1, 1000 Hypothesis trials)." |
| OC-P2 | A detail-refresh token becomes uncommittable if, since it was minted, any newer SSE frame was accepted or a second `begin_detail_refresh` call superseded it — identically regardless of which of the three triggers (handshake/gap/silence) minted the token, since the trigger is inert metadata the fencing check never consults. A token nothing has superseded always commits successfully. | M3 | Opencode section: "Verified (opencode spike, property 2, 1000 trials): `can_commit_detail` checks `session.input_watermark == token.input_watermark`, so ANY newer accepted SSE frame since a token was minted invalidates it automatically — this protection is generic over *why* a resync was requested, not trigger-specific." |

**Note on OC-P1's milestone.** It would be natural to assume every opencode-spike
property belongs to M3 ("opencode-adapter-specific") because it lives in the
opencode spike file. That is wrong for OC-P1: PLAN.md's M1 bullet explicitly
claims `Fence::accept_sse`'s write site as one of M1's *two* shared write
sites ("both write sites (Claude's inside `SessionMachine::apply()`,
opencode's at `Fence::accept_sse`'s success path)... Lands in
`session_state/machine.rs` **and** `opencode/mapper.rs`'s `accept_sse`").
OC-P1 is the write-site-discipline property, owned by M1 even though it is
tested against opencode-specific code. OC-P2 (the silence-timeout resync
fencing) is the one that is genuinely M3-specific, per PLAN.md's M3 bullet.

Opencode's `PROVEN` count (5) does not signal a naming problem the way
Claude's does — it splits cleanly as: OC-P1 proven twice (one concrete
demo + one 1000-trial property-based test), OC-P2 proven three times (one
concrete demo showing the reject direction, one concrete demo showing the
mirror/accept direction in the same function, one 1000-trial property-based
test covering both directions together). Both of the plan's 2 named
properties match a real, fully-proven spike property 1:1.

---

## Mismatch findings (required by contract)

### (a) Spike-proven, but the source plan's prose never names it

- **CLAUDE-INV5.** The plan's Verification section says "13 named proven
  properties (**INV1-4**, Scenario 1-3, targets 1-9)" — INV5 is never
  included in that enumeration, anywhere in the plan document, despite
  being proven by a 1000-trial adversarial Hypothesis test in the spike
  (`test_inv5_no_permanent_idle_block_event_independent`).
- **CLAUDE-TDUP** (duplicate `PostToolUse` for an already-closed tool is a
  no-op). Tested (`test_duplicate_posttooluse_for_already_closed_tool_is_a_noop`)
  and printed under the "Tombstones (targets 4/5)" `PROVEN` line, but it is
  neither target 4 nor target 5 by the file's own docstring definition of
  those two targets (both defined narrowly as the TTL-cancel and
  unconditional-expiry behaviors). The plan's Tombstones section describes
  the TTL-cancel mechanism at length but never separately names "duplicate
  close is a no-op" as its own property.

### (b) Plan-named, but the spike does not actually prove it

- **CLAUDE-T5B (tool_id reuse).** The plan states this as **verified**:
  "Precondition (**verified**): `tool_use_id` is the Anthropic API's own
  tool-use-block id, generated per invocation, opaque, no realistic reuse
  risk within one session's lifetime." The spike itself explicitly
  disclaims this as proven: it is unasserted prose at the end of
  `__main__`, and the file's own words are "this is an assumption about an
  external system, not something this codebase enforces or could enforce."
  The plan's "verified" is stronger than what the spike establishes.
- **"target 1."** The plan's range "targets 1-9" implies nine distinctly
  numbered targets exist. The spike's code comments only label targets
  2, 3, 4, 5, 6, 7, 8, 9 — no comment, docstring section, or `PROVEN` print
  anywhere in the file is labeled "target 1." This may simply mean "target
  1" refers to the pre-existing v3/v4 baseline model (pure time-based
  expiry, predating the three v5 additions numbered 1-3 in the docstring,
  which map to targets 3/4-5/2 respectively) rather than a distinctly
  numbered proof — but the file does not say this, so it is left as an
  open question for the advisor rather than resolved here.

## Other findings worth flagging (not required by the acceptance criteria, but directly bear on "spike as authoritative behavioral reference")

- **`MAX_LIFETIME` value differs between spike and plan.** The Claude
  spike defines `MAX_LIFETIME = 900.0  # 15 min, matches reclassify.rs's
  R3 window`. The implementation plan's Core rules state: "**`MAX_LIFETIME`
  = 45 minutes**, applied to both tool and turn leases." Every Claude-side
  property above is stated and tested generically in terms of the symbol
  `MAX_LIFETIME`, so the properties themselves should transfer to a
  45-minute bound without re-deriving new tests — but the spike as
  literally run proves its properties at 15 minutes, not 45. Worth a
  one-line note in the M1 Review Frame so a reviewer doesn't mistake the
  spike's own constant for the constant being implemented.
