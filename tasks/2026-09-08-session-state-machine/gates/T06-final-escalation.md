# T06 final — escalation brief

**Area:** `opencode/mapper.rs` and `mapper_tests.rs`; freshness of
quarantine re-admission proof across newer detail/SSE/sweep operations.

**Calibration:** delivery profile v1 · T06 contract / Review Frame v3.

**Pass count:** The v2 review led to the v3 fix pass; v3 review led to an
explicitly authorized targeted third pass; this fresh final review still
found the residual below. The reviewer made no edits and no task commit
exists. No fourth pass is authorized automatically.

**Residual finding — High:** `re_admission_proof` is set by a successful REST
response, but newer operations do not invalidate or supersede it. A newer
detail refresh, accepted quarantined SSE, or newer sweep can begin while the
old proof remains stored. `complete_re_admission()` checks only that some proof
exists, so it can re-admit before the newer response arrives. A later complete
absence result can then fail to tombstone the route because it was re-admitted
after that sweep began.

**Required semantics:** proof must be tied to the current fence state or
invalidated when a newer conflicting operation begins. Re-admission must be
blocked until current REST proof arrives after the newer detail/SSE/sweep
activity. Add regressions for proof followed by newer detail, quarantined SSE,
and sweep activity before attempted re-admission.

**Conformance:** SSE/durable ordering, typed observations, question success,
fragment bounds, per-session sweep isolation, and full verification pass. The
cross-kind fence and quarantine acceptance areas fail only on this stale-proof
race; required regression evidence is incomplete. No profile or Review Frame
challenge was raised. The finding is a supported-workflow silent-corruption
risk and is not deferrable.

**Requested advisor ruling:** decide whether this is a final withheld task or
authorize one explicitly targeted fourth implementation pass in the existing
T06 mapper/test workspace. If authorized, preserve v3 ownership and require
a fresh review focused solely on proof invalidation/current-fence freshness;
no fifth pass is automatic.
