# T06 v3 — escalation brief

**Area:** `opencode/mapper.rs` and `mapper_tests.rs`; per-session sweep
eligibility and quarantine re-admission proof freshness.

**Calibration:** delivery profile v1 · T06 contract / Review Frame v3.

**Pass count:** 2 review passes in substance: v2 review findings were fixed
in the v3 implementation pass; a fresh independent v3 review still found the
following above-line residuals. The fresh reviewer made no edits and no task
commit exists.

**Residual findings:**

1. **High — sweep fence is global across sessions.**
   `OpenCodeRefreshFence::can_commit_sweep` rejects the entire sweep when any
   baseline session has newer activity. Activity for session A therefore
   suppresses valid absence tombstones/observations for unaffected session B.
   With continuous SSE activity in A, vanished sessions may never quarantine.
   Required behavior is per-session eligibility: suppress A's absence decision
   while still committing B's valid result. Missing regression: two admitted
   sessions, newer A activity, sweep omits both, B receives its tombstone.

2. **High — stale quarantine re-admission proof survives a newer complete
   sweep.** After a quarantined route receives successful detail proof,
   `re_admission_proof` remains stored. A newer complete sweep omits the
   quarantined route but does not invalidate that proof because tombstoned
   routes are excluded from the missing-route loop. Later admission can use
   stale proof even though the newest authoritative list says the route is
   absent. The proof must be invalidated by the newer complete absence result,
   or admission must verify proof freshness against the latest sweep watermark.

**Conformance:** The reviewer reports SSE mapping, durable sequence fencing,
typed observations, question success, fragment bounds, and full verification
passing. Local operation fencing is partial, and sweep/quarantine acceptance
is failing solely on these two residual race/lifecycle defects. No profile or
Review Frame challenge was raised; question cancellation remains deferred.

**Disposition:** Both findings are supported-workflow silent-corruption risks,
not deferrable. They are local to T06's owned mapper/tests and are likely
correctable, but they remain after the permitted two-pass refine-loop budget.
No third implementation pass is authorized by the loop automatically.

**Requested advisor ruling:** confirm the exact correction semantics and
whether the conductor may request an explicitly authorized targeted third pass
from the existing T06 implementer, or whether the task should remain withheld
for user direction. Required tests are per-session sweep isolation and
newer-complete-sweep invalidation/freshness of quarantine re-admission proof.
