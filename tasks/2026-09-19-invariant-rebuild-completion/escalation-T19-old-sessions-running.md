# Escalation — T19 post-landing: old sessions render as `running` (T19's own rollback trigger)

**Opened** 2026-09-21 · **stage** execution → escalation · **task** T19 (gated at `9feda68`;
this concerns that commit and the model under it) · **calibration** delivery profile v1, contract
T19 v2, Review Frame v2 · **raised by** Ajeesh's live report ("showing opencode session that have
had no activity in a while"), then measured by the conductor · **open**.

## Why this is an escalation and not a re-dispatch

T19's contract carries a **binding rollback trigger** whose inverse reads: *"a closed or historical
session still rendering as current after the change … **blocks the commit** rather than reverting
it."* Ajeesh reports exactly that, and the measurement below confirms it. The gate report's
acceptance 3 was satisfied **as written** (these sessions do carry a `Running` attention whose basis
categorizes it live) — so what is falsified is not T19's implementation but the **assertion the
exemption rests on**. That needs an adjudication about the model, so it goes to the advisor rather
than back into the loop.

## Measurement (live, T19 build, `--json`, window 900 s)

Installed binary 14:56 (post-T19), tip `d055e01`, read-only REST against Ajeesh's own server:

```
inventory.counts: sessions 500 · running 16 · idle 484 · needs_you 0 · unknown 0
layout.counts:    sessions 129 · 9 rows rendered
16 running sessions: last_activity_age_secs 150 545 s (1.7 d) … 1 101 456 s (12.7 d)
                     current_action empty, needs_kind null
```

Every visible session is stale by two orders of magnitude past the window. Contrast with T18's live
proof on the same server: **500/500 `Idle`, 0 rendered rows** — so nothing about the underlying
model changed between the two; only the mask did.

## Root cause (read-only trace, `file:line`)

1. **The mapper asserts openness on an inconclusive probe.** `is_running`
   (`opencode/mapper.rs:2296-2301`) **defaults true** for a `NotRequested` and for a `Failed`
   message probe. The probe/fetch gates (`opencode/mod.rs:1115-1130`, `:1273-1298`) emit
   `NotRequested` precisely when a `limit=1` newest-message probe does not read *finished*, and
   `latest_message_finished` is false when the newest message is a **user** message, an
   **unfinished assistant** message, or absent (`crates/opencode-client/src/opencode.rs:320+`).
   So a session whose last message is a user message (an aborted or unanswered prompt) maps to
   `ObservedTurn::OpenNow` (`mapper.rs:2212-2221`).
2. **That opens a turn that nothing re-evaluates.** `machine.apply_observed_turn`
   (`session_state/machine.rs:1056-1091`) opens `Phase::Running { TurnBasis::FirstObservedOpen }`
   on an idle route; a later identical observation is a no-op (`:1060`). No runtime path
   re-evaluates a silent session's turn except a reconnect resync or an SSE frame — and both
   re-derive the **same default-true** `OpenNow`, so the turn is self-confirming.
3. **Nothing expires it.** OpenCode is admitted `None` (`opencode/mod.rs:1452`), so
   `LivenessBasis::category` never consults elapsed time (`snapshot.rs:311-312`) and reads
   `Running` for any age while `turn_open`.
4. **T19's amended `W` arm then exempts it** (`shell/reclassify.rs:185-193`) — the pre-T19 arm
   demoted on age alone, which is the only thing that hid these 16, and that demotion was a
   render-time classification change, never a write to canonical state.
5. **Notable:** the removed 30-second heartbeat never covered them either — a `FirstObservedOpen`
   turn with no open tool is **not** heartbeat-eligible (`machine.rs:452-460`). So this class was
   always invisible-by-demotion, and the heartbeat was never its safety net.
6. The transitional `map_sweep`/`AdmissionRequired` path is **dead at runtime**
   (`begin_sweep` is `#[allow(dead_code)]`; no non-test constructor of `RestObservation::Sweep`),
   so it is not a contributor.
7. **The same class exists for Claude**, bounded today by the ten-minute lease — which is exactly
   why T17 v4 adopts the visible-`Unknown` shape for it.

## Contested views

- **Conductor:** T19's exemption is correct in principle and its *premise* is false: a REST
  observation that could not establish closure is **not** evidence that a turn is still open.
  Either the mapper must stop asserting openness it cannot support, or the classifier must require
  a **currently-attested** fact rather than structural openness — the same distinction the advisor
  has just drawn for Claude ("process evidence, not turn-terminal evidence").
- **Implementer/reviewer:** not consulted on this; their gate was satisfied as written.
- **Ajeesh:** reported the symptom.

## Evidence and consequence

- **Supported:** 16/500 sessions, reachable on every cold start (they are derived from the server's
  own list, not from a race), stable and reproducible.
- **Likelihood:** certain — it is the current state of his display.
- **Recoverability:** not self-healing; the open turn is self-confirming and no path re-evaluates it.
- **Non-deferrable:** it is the same "no false state" bar on the surface the user actually looks at,
  and T14 builds on this classifier while T17 consumes the same rule — fixing it after both land
  means re-verifying both.
- **Retrofit cost:** the mapper-side fix touches the turn decision that T13/T13b/T13c's
  cold-start admission and selective-failure work established, so doing it under the wrong ruling
  risks reopening that; the classifier-side fix touches the rule T14 and T17 both build on.

## Candidate fix surfaces (enumerated, not recommended)

- **(i) Mapper: default-unknown instead of default-open.** An inconclusive probe
  (`NotRequested`, `Failed`) must not produce `OpenNow`; it produces no turn assertion (or the
  established unavailable/unknown outcome). Touches `opencode/mapper.rs` (`is_running`,
  `observation_kind`), `opencode/mod.rs` (the two gates), and the T13b/T13c tests that pin the
  current default. Risk: the cold-start display of a genuinely in-flight session must not regress
  — the check for that is a session whose newest message really is a running assistant message.
- **(ii) Classifier: require current attestation.** The `W`-arm exemption applies only while the
  turn's openness is currently attested — for OpenCode an event-attested turn or an observation
  whose source evidence is inside `W`; a `FirstObservedOpen` turn whose evidence is older than `W`
  becomes the **visible `Unknown`** state (T17 v4's shape), never `Idle`-hidden and never
  indefinitely `Running`. Touches `shell/reclassify.rs` (+ possibly the basis, to carry the turn
  basis kind), and restates T19 acceptance 2/3.
- **(iii) Both** — (i) removes the fabrication, (ii) makes the classifier robust to any future
  producer that asserts openness it cannot sustain.
- **What must not happen:** a new threshold, a harness-name branch, or hiding the sessions again by
  age alone (that would re-mask the defect and re-break the live case T19 exists to protect).

## Cross-task consequence

If the ruling is (ii) or (iii), the rule becomes shared with T17 v4 — the OpenCode
`FirstObservedOpen`-past-`W` case and Claude's live-pid-past-`W` case become the same shape
("current attestation decides; prolonged silence is visible `Unknown`"). That is a contract change
to both T19 and T17, and T14 (which deletes the sweep and keeps this classifier) must be checked
against the resulting rule before it dispatches.

## Disposition

_Pending — recorded here when the advisor rules, then relayed to `decisions.md` and closed with the
next-action line it implies._
