# T07 — refine-loop escalation

**Task:** corrective adapter-runtime apply/publication handoff  
**Contract:** v1 with Review Frame v1  
**Pass:** 1  
**Verdict:** escalated; not gateable

## Independent reviewer findings

The fresh `luna-high` reviewer confirmed the required build/test/lint/format
commands pass, but found above-line seam defects:

1. **High — OpenCode re-admission accepts an actively aliased key.**
   `re_admit` rejects only the quarantined route's own old key, not a key
   currently bound to another live route. This violates caller-supplied fresh-key
   lifecycle and can publish under the wrong identity.

2. **High — OpenCode Gone failure has no retry/progress boundary.** A mapper
   output may contain events and tombstones; if Gone enqueue fails after prior
   output succeeds, retrying can re-apply events or operate on a removed key.
   The handoff lacks a pending tombstone protocol.

3. **High — Gone identity conversion is not enforced by the handoff.** Generic
   publication output is resolved separately by callers, and identity removal
   can happen before an asynchronously buffering sink has consumed the Gone. The
   publication-before-removal guarantee is not made structural or proven.

4. **Medium — stale keys are not rejected after removal.** A removed key can be
   manually re-admitted/bound to a later native route; no retired-key test exists.

5. **Medium — integration evidence is incomplete.** Missing tests cover mapper
   publication/Gone ordering and failure, OpenCode heartbeat identity, Claude
   child/no-ID attention routing, real map-and-publish rejected/overlapping
   starts, and common admitted-key lifecycle.

The reviewer also confirmed exactly-once single-event coverage, receipt-driven
Claude binding on sink failure, generic heartbeat behavior, and preservation of
T03/T05/T06 tests. Delivery-profile deferrals do not cover these findings.

## Triage

All three high findings are Correct now and block the gate. The medium stale-key
case is also a contract acceptance item, not deferrable. Missing tests are
required evidence for the same supported lifecycle. No code changes are
authorized until the advisor confirms the fixes remain within T07 ownership
and whether the Gone retry protocol requires a contract version bump.

## Pass 2 review

**Verdict:** escalated again; no gate. Sol's second-pass authorization fixed
active-key aliasing and resumable partial-output retry, but the independent
reviewer found two remaining above-line defects:

1. **High — Gone is still not structurally delivered as `SessionEvent::Gone`.**
   The shared sink accepts generic `PublicationOutput`; Claude/OpenCode
   materialize the core Gone separately and discard that value before the shell
   enqueue. An asynchronous/buffering sink can therefore still lose identity
   before cleanup. This violates contract §5.
2. **High — OpenCode does not permanently retire the old key after
   re-admission.** Re-admission removes the old identity but does not add the
   old key to the retired-key set, so a later route can bind that stale key.

The reviewer also found medium evidence gaps: Gone tests inspect generic output
and manually resolve it rather than proving the authoritative sink receives a
core Gone, and some mapper lifecycle tests still exercise compatibility helpers
instead of the authoritative map-and-publish path. All required checks pass;
T05/T06 remain green. Per refine-loop, a third pass is not automatic and awaits
advisor disposition.
