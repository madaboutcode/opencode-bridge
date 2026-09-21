# Escalation — T19: the window exemption loses an attention-bearing wait (`NeedsYou`)

**Opened** 2026-09-21 · **stage** execution → escalation · **task** T19 (OpenCode heartbeat
removal, Milestone 4a) · **calibration** delivery profile v1 (approved 2026-09-19), contract
T19 **v1 sealed**, Review Frame v1 · **pass count** 1 of 2 (the loop stopped on the finding, no
third pass sought, nothing committed) · **open** (awaiting the advisor's disposition).

**Status of the durable trace** — this file was written before the adjudication so a crash
mid-escalation cannot lose the case. `evidence/T19-needsyou-inventory.md` will be appended as
the supporting inventory when it lands; the brief sent to the advisor is this file plus that
inventory.

---

## Files / area in play

- `crates/dashboard/src/session_state/machine.rs` — `attention()` (the masking branch),
  `heartbeat_eligible*`, `liveness_basis()`.
- `crates/dashboard/src/snapshot.rs` — `AttentionState::{Running,Stale,NeedsYou,Idle}` shapes,
  `LivenessBasis`.
- `crates/dashboard/src/shell/reclassify.rs` — the W arm (the exemption T19 sealed) and the
  lease pass.
- `crates/dashboard/src/json_stream/{comparable,dto}.rs` — the `--json` projection of the
  same classifier.
- `crates/dashboard/src/opencode/mod.rs` + `mapper.rs` — the heartbeat lane T19 removes.

## The finding (reviewer's relay, implementer's independent probe)

T19's sealed rule defers age-demotion in the W arm only for `AttentionState::Running` whose
existing `liveness.category(now)` is still `Running`. But `machine.attention()` **masks** an
open turn/tool as `AttentionState::NeedsYou` when an active human wait exists, and
`NeedsYou` carries **no liveness basis** into `SessionSnapshot`. So the sealed rule cannot see
that a permission wait is backed by an open turn/tool.

Consequence: an unmet permission wait with an open tool loses its 30-second republish (the
heartbeat's eligibility includes the open-tool/open-turn condition), and **at `W` = 15 min it
is age-demoted to `Idle` and hidden** — an attention signal silently disappearing from the
surface. Reproduction was by a 20-minute probe (per the reviewer's relay); the run is waiting
on the implementer's written brief for the exact path and method.

## Contested views

- **Reviewer (`luna`-binding) disposition:** real, reachable, must escalate. No compliant
  closure exists purely from existing snapshot facts; a broad `NeedsYou` exemption would
  violate the contract's no-false-positive direction.
- **Advisor (preliminary, 2026-09-21):** agrees — real, non-deferrable contract/decomposition
  gap; stop is correct; a blanket `NeedsYou` exemption is unacceptable because it would keep
  historical closed verdicts current; if the snapshot masks liveness in `NeedsYou`, the
  `session_state` read-only boundary is **falsified and must be amended**; the implementer must
  not invent the surface.
- **Conductor disposition:** agreed with the stop. My hypothesis is stated under "Why it isn't
  converging" below.
- **Implementer (`deepseek-flash`-binding) disposition:** agreed with the reviewer; brief
  pending.

## Evidence and consequence

- **Supported scenario:** an OpenCode session that raises a permission gate while a tool/turn
  is open, with no further traffic. Before T19 the 30 s republish kept it inside `W`; after
  T19's sealed rule it demotes at 15 minutes.
- **Likelihood:** high and ordinary — a permission wall is precisely the state that produces
  no further traffic, which is why it was the case the heartbeat covered.
- **Recoverability:** not self-healing. Nothing wakes the session; the tile stays hidden until
  Ajeesh interacts elsewhere, and the JSON consumer sees `idle` for a session that is waiting
  on him.
- **Non-deferrable impact:** the delivery profile names a lost attention signal as
  non-deferrable, and this is the attention signal (§ the run's release bar). It also silently
  inverts the product's purpose: the one state that exists to pull the user back is the one
  that ages out of view.
- **Retrofit cost if deferred:** the surface decision would be made by T17's implementer under
  the same pressure, on the Claude side, for the same class of state — i.e. the same defect
  written twice, with the two halves drifting.

## Why it isn't converging (conductor's hypothesis, for the advisor to test)

T19's mechanism was derived from the *Running* case because the inventory traced the lease as it
appears in the snapshot — as a mandatory field of `Running`/`Stale` — and the W arm as a pure
age predicate. Both are true, but the inventory answered the question "where does the lease
survive into the snapshot" rather than "which attentions assert adapter-asserted current
liveness". `NeedsYou` is a **presentation collapse of the liveness question**: `attention()`
decides the wait outranks the open turn and encodes only the verdict, discarding the open-turn
fact on the way. So the classifier cannot ask the harness-neutral question the policy requires
("does this session's adapter still assert current liveness?") for exactly the state where the
answer matters most. My hypothesis is therefore that this is a **modelling gap in how attention
is represented**, not a wording gap in T19 — and it is why the sealed `session_state` read-only
boundary cannot hold.

## Implementer's probe (deterministic, scratch test since deleted)

Method: a real `SessionMachine` admitted with `None` (OpenCode's untimed admission);
`ToolStarted(call_1, RequiresHumanInput(Permission))` at t=0; `HumanAttentionRequested(Permission,
related_tool=Some(per_1))` at t=1; then `reclassify(ts(20 min), Window::Minutes(15))`.
Output: `attention = NeedsYou { kind: Permission, turn_ended: Timestamp(0) }` ·
`heartbeat_eligible at 20 min = true` · **`post-reclassify attention = Idle { last_update:
Timestamp(1) }`**. Meaning: the removed lane would have republished this session; the sealed rule
hides it. Passes used: **0 substantive** — the implementer deliberately did not freeze a
candidate while the mechanism is under amendment.

One more fact from its brief that contradicts contract v1's own equivalence argument:
`overview.md` R3.4 (`:189-192`) *documents* that the heartbeat kept a `NeedsYou`-badged session
with an open tool fresh — so v1's "the removed lane was doing nothing except keeping
`last_updated` fresh enough to survive this arm" was true for `Running` and false for this case.

## The distinction the ruling must draw

The predicate must separate (i) an attention-bearing open turn with a **live** wait from (ii) a
**stale/closed verdict** that a blanket exemption would wrongly keep current. Facts, all
`file:line`-cited in `evidence/T19-needsyou-inventory.md`:

- `machine.attention()` returns `NeedsYou` from **two** sources: the active-wait branch
  (`machine.rs:1478-1482`, liveness never computed) and a closed `Phase::Idle { verdict: Some }`
  branch (`:1493-1499`, nothing open). `NeedsYou { kind, turn_ended }` (`snapshot.rs:158-161`)
  cannot tell them apart — `turn_ended` is `wait.since` in one case and the terminal event's
  timestamp in the other.
- The removed lane's eligibility (`machine.rs:452-460`; `blocking_turn`/`blocking_tool_exists`
  `:470-497`) **never inspected the wait**, so it covered exactly the live wait-bearing open turn
  and never the closed verdict. That asymmetry is the fact the classifier needs.
- No field already in `SessionSnapshot` carries it; the only candidate that can be **re-evaluated
  at render time** is the already-computed `LivenessBasis`, carried on `AttentionState::NeedsYou`
  (a bare boolean or timestamp is unsound: a decision frozen at machine time cannot honour an
  expired timed lease, and a new age bound would be a new threshold). Any such change touches
  `session_state`/`snapshot.rs` — the boundary T19 declared read-only, which is therefore
  falsified.
- The JSON DTO maps only `state`/`needs_kind` for a needs-you session, but because the classifier
  runs before DTO mapping, a rule on the snapshot reaches both projections with no wire change.

## Cross-task consequence (for the ruling)

If the fact must be added to the snapshot, T17 is affected: Claude's lane is removed by T17 for
the same reason, and T17 behavior 5 (`contracts/T17-claude-lease-removal.md:103-106`) covers only
an "already-open turn" and explicitly says it must not change `Idle`/`NeedsYou` — so a
permission-waiting Claude session — the primary Claude attention case — would have the same
masking gap. The ruling should say whether the surface and the predicate are shared (T19 defines
the surface, T17 consumes it) and whether T17's contract needs the same amendment.

## Consequence and non-deferrable impact

An unmet permission wait with an open tool is precisely the state that produces no further
traffic — which is why the deleted lane covered it — so the loss is ordinary, not exotic, and it
is not self-healing: nothing wakes the session, and the `--json` consumer reports `idle` for a
session that is waiting on Ajeesh. Delivery profile v1 names a lost attention signal as
non-deferrable, and this inverts the product's purpose: the one state that exists to pull the
user back would age out of view. Retrofit cost if deferred: the surface decision would be made by
T17's implementer under the same pressure for the same class of state, writing the defect twice.

## Disposition

_Pending — written here when the advisor rules; then relayed to `decisions.md` as a decision
entry and closed with the next-action line it implies._
