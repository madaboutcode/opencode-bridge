<!-- Instantiated at scoping. Drafted by the advisor from advisor-brief.md.
     Ajeesh approves material release posture. Referenced by path, never pasted
     into spawn prompts. -->

# Delivery Profile — invariant-rebuild-completion

**Status** — approved · version: 1 · approved: 2026-09-19 by Ajeesh

**Source facts** — `tasks/2026-09-19-invariant-rebuild-completion/advisor-brief.md`;
the source design `tmp/state-tracking-invariants-design.md` refined into
`tasks/2026-09-14-invariant-rebuild/design.md`; `docs/specs/dashboard/client.md`
(R4, R1.7), `docs/specs/dashboard/visuals.md` (R6.9),
`docs/specs/dashboard/CLAUDE.md` (R14); Ajeesh's 2026-09-19 decision to pull the
`FirstObservedOpen` display fix out of this run and ship it standalone, with a
retest obligation in Milestone 6. Scale and workflows below are taken from
these sources, not assumed.

**Release context** — stage: completion of a partially-landed redesign (Invariant 1
landed at `06d1c65`; Invariants 2–4 outstanding, Invariant 3's status unknown) ·
users and scale: exactly one — Ajeesh, who is maintainer, operator, and sole
consumer; no hosted service, no external users, no multi-tenancy, no concurrency
beyond one TUI process per machine · purpose: remove the timer-cascade failure
mode named in the source design's Problem Statement, and remove the
misleading-display defect confirmed on 2026-09-19 (unrelated sessions rendering
identical `running Nm` values derived from process connect time).

Ships by merge to `main` plus the maintainer rebuilding and reinstalling his own
local binary at his own discretion. There is no deploy, no rollout, no blast
radius beyond one developer machine — but also **no staging environment**: the
only environment in which this can be observed is Ajeesh's live working setup,
and he has restricted running processes against it. See Release bar.

**Supported workflows** — the ordinary paths this release must make dependable:

1. Ajeesh runs `agentgrid`, and each watched session's displayed state
   (`Running` / `Blocked` / `NeedsYou` / `Idle`) reflects what the harness
   actually reports.
2. A session that is genuinely waiting on him becomes visible as such —
   the tool's reason to exist.
3. A displayed elapsed duration is either true or absent. Never a number
   derived from the dashboard's own connect time presented as session fact.
4. Sessions discovered after the TUI started, and sessions already mid-turn
   before it started, both appear with correct state.
5. Reconnect after an SSE break re-establishes correct state without a
   periodic sweep (Invariant 4's central claim).
6. Watching does not destabilise the opencode2 server being watched.

**Release bar** — non-deferrable for this run:

- **Task acceptance**: each invariant's stated rule holds, with a named
  falsification test per invariant. _Resolved: falsification observables named
  per invariant in PLAN.md's Boundaries section (Invariant 1: spec sync only,
  nothing to falsify; Invariant 2: injection seam, a blocking condition on
  Milestone 0; Invariant 3: `open_tools` empty after a REST terminal
  observation; Invariant 4: the two-step-deletion divergence log)._
- **No false state.** Misreporting a session's state, or presenting an
  unknowable number as known, is a correctness defect, not a cosmetic one.
  This is the defect that opened this run.
- **No lost attention signal.** A regression that makes a session needing
  Ajeesh less visible is non-deferrable regardless of frequency.
- **Safety-net removal is evidenced, not assumed.** Invariant 4 deletes the
  60s reconcile sweep and both synthetic heartbeat loops — mechanisms
  `client.md` R1.7 currently calls "a free safety net." Deleting them requires
  positive evidence that the replacement (SSE keepalive/disconnect detection +
  handshake; `kill(pid, 0)`) covers the cases they covered, plus a stated
  rollback trigger.
- **Spec conformance checked before design, per task.** Which requirement
  already governs this state, and what does it already say. This run exists
  partly because that check was skipped twice.
- **Spec sync in the same change.** `client.md` R4/R1.7, `visuals.md`, and
  `CLAUDE.md` R14 are amended alongside the behaviour they describe, not after.

**Deferral posture** — credible but deferrable here, given one user on one
machine with no persisted dashboard state:

- Performance and scale beyond ~30 projects / ~120 sessions. Bounded and
  observable by the only user.
- Recovery from opencode2 server behaviour outside its documented contract.
  Assumption: the server behaves as `SPEC.md` describes; divergence is a
  finding to record, not to defend against speculatively.
- Cosmetic and layout concerns not touching state truthfulness.
- Anything requiring multi-user, auth, privacy, or persistence reasoning —
  out of this product's shape entirely; reject rather than defer.
- The stale `tmp/conductor/2026-09-10-liveness-lease.run-state.md` and the
  superseded T03 tree. Out of scope for this run's work, but they need a
  named owner or they stay stale indefinitely.

## Finding Disposition

- **Correct now** — evidenced defects against the release bar, plus unapproved
  implementation scope beyond the supported release.
- **Preserve foundation** — keep the minimum seam needed to avoid disproportionate
  retrofit cost; record the constraint in `decisions.md`, but do not build the
  future behavior.
- **Defer with trigger** — append a credible, bounded concern to `deferred.md`
  with scenario, consequence, assumption, and promotion trigger.
- **Reject** — do not turn scenario-free hypotheticals or alternative design
  preferences into known issues.

Frequency alone never decides disposition. A reviewer may challenge this profile
with evidence that a real workflow or non-deferrable consequence was misdrawn.
Preserve contested classifications in the gate report; do not silently downgrade
them.

**Amendment** — the advisor may propose changes, but material changes to supported
workflows, risk posture, or non-deferrables require Ajeesh's approval and a
`decisions.md` entry naming affected tasks and deferrals.

**Approved amendment — unavailable per-session observations (2026-09-19, Ajeesh;
T13c).** When the dashboard cannot establish a session's current turn state
because its required observation is unavailable, it displays an explicit
per-session unknown/degraded state rather than resolving the uncertainty into
`Running` or ordinary `Idle`. This is the approved interpretation of the
non-deferrable **No false state** and **No lost attention signal** bars when they
conflict: uncertainty must be truthful and visibly attention-preserving, not
guessed or hidden. Supported workflows therefore include a session remaining
visibly unknown in both the TUI and `--json` until newer harness evidence
establishes its current state; this marker is distinct from global connection
health. This amendment affects T13c. No other release context, supported
workflow, release bar, deferral posture, or rollback trigger changes.

**Approved amendment — stale unattested OpenCode observations (2026-09-21/22, Ajeesh;
T21).** When OpenCode's current turn cannot be attested from the available REST evidence, the
shared effective classification uses the existing active window W. Inside W, the session remains
visibly `Unknown` in TUI and JSON so a newly submitted prompt or transient observation failure does
not disappear while truth is being established. Outside W, that stale unattested observation is
effectively `Idle`: it is hidden and counted Idle consistently across TUI layout/counts and JSON
inventory/layout/per-session records. This is an uncertainty policy, not a claim that the harness
reported the turn closed. Accepted risk: because OpenCode may be silent beyond W and its API omits
persisted terminal truth (live measurement 2026-09-21/22: the session object does not serialize
`outcome`/`time.idle` at all, and `time.updated` is a creation timestamp that does not advance during
a turn), a genuinely active or attention-bearing but unattested session may be demoted and hidden.
Ajeesh accepts that false-negative risk to prevent unbounded historical Unknown records occupying the
dashboard. It narrowly supersedes T13c's rule that unavailable state remains visible until newer
evidence, only for stale OpenCode unattested observations outside W, and T19 v3/v4's
visible-Unknown-past-W outcome and "hidden-by-age" blocker for that same class. It does not supersede
T19's typed attestation rule, active-wait liveness, the attestation-aware rollup invariant, or T17
v5's pending loss-blind Claude semantics. Reversal: one observed genuinely active or
attention-bearing session hidden by this rule restores visible Unknown for the stale-unattested class
and reopens the evidence basis. Affects T21 and the final Milestone 6 review, which must revalidate
4a with this amendment.

---

## Advisor's note on this draft (resolved during scoping)

This draft originally flagged three items as drafted from absent facts. All
three were closed by the subsequent scoping loop, recorded in PLAN.md:

1. Falsification tests — named per invariant in PLAN.md's Boundaries section.
2. Verification posture — PLAN.md's "Verification posture" section defines
   two-step deletion, the observation window, and who observes what (Ajeesh
   runs the checker on his live setup, for a window he chooses).
3. Safety-net removal rollback trigger — PLAN.md's "Verification posture"
   section states three explicit triggers (under-reporting divergence blocks
   deletion; any single post-deletion lost-attention-signal reverts;
   recycled-PID falsification is a named fixture case for Invariant 4b).

No open questions remain in this draft. It is ready for Ajeesh's material
approval.
