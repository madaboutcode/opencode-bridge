# T07 — adapter-runtime apply/publication handoff

**Contract:** v1 with Review Frame v1
**Gate:** report-only (refine-loop)
**Verdict:** passed
**Advisor:** `sol` final targeted-pass authorization and disposition on 2026-09-09

## Conformance

**Yes.** The final independent `luna-high` reviewer found no residual
above-line findings. The implementation satisfies the T07 contract without
reopening T03 reducer semantics or the individually green T05/T06 gates.

The authoritative handoff now applies each canonical event once, publishes its
result without re-application, returns typed retained-`ToolStarted` receipts,
and commits Claude bindings only from successful receipts. Admission is
caller-supplied for both mappers, with active and retired key rejection and
bidirectional native/key and key/core-identity bindings. Heartbeats resolve
through the same identity lifecycle. Gone materializes as a self-contained
identified `SessionEvent::Gone`, enqueues before machine/identity cleanup, and
retains pending state for retry after sink failure without replaying committed
output.

## Passes used

1. **Initial implementation + independent review.** The implementation passed
   the required checks, but review found active-key aliasing, incomplete Gone
   retry state, non-structural Gone identity delivery, stale-key reuse, and
   missing authoritative integration evidence.
2. **Corrective pass + same-reviewer verification.** Sol authorized bounded
   Correct-now fixes. Active-key rejection, resumable partial-output retry,
   retired-key tracking, identity ordering, and focused tests were added. The
   reviewer still found the structural Gone delivery gap and missing OpenCode
   retirement after re-admission.
3. **Final targeted pass + fresh independent review.** Sol authorized exactly
   one final targeted pass. The handoff was changed to enqueue self-contained
   identified Gone events, OpenCode fresh-key re-admission now retires the old
   key atomically, and the authoritative map-and-publish tests were completed.
   The fresh final reviewer returned PASS with no residual above-line findings.

## Verification evidence

The final reviewer ran:

- `make build`
- `make test` — 635 unit tests passed; integration suites passed; 1 ignored
- `make clippy`
- `make fmt`
- `git diff --check`
- Focused Claude, OpenCode, and publication tests

The final review specifically verified exactly-once apply/receipts, identified
Gone enqueue before cleanup, partial-Gone retry without duplicate application,
atomic fresh-key OpenCode re-admission with old-key retirement, caller-supplied
keys, stale-key rejection, heartbeat identity, child/no-ID routing, and T03/T05/
T06 regression coverage.

## Deferred

No new deferrals. The approved delivery-profile deferrals remain unchanged:
question-tool failure/cancellation, uncorrelated Claude permission resolution,
concurrent human waits, Claude parallel-tool ordering, and admission exhaustion.

## Skipped

No above-line T07 concerns were skipped. Only the approved delivery-profile
concerns above remain outside this task's release envelope.

## Residuals

None. T07 is gateable and may be landed. A fresh M3 fit review is still
required before T08 decomposition or M3 sign-off.

## Challenges / contested dispositions

The first reviewer escalated five findings. Sol ruled them bounded T07 fixes
within contract v1 and authorized a second pass. The second review escalated two
remaining high findings. Sol ruled those explicit §3–§5 and §7–§8 violations,
authorized one final targeted pass, and prohibited any further pass. The final
fresh review found no residual defect. T05/T06 remain individually green and
closed throughout.
