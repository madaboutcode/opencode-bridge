# T06 — escalation brief

**Area:** `crates/dashboard/src/opencode/mapper.rs` and
`mapper_tests.rs`; OpenCode-private sweep/detail/SSE ordering and
post-tombstone lifecycle.

**Calibration:** delivery profile v1 · T06 contract / Review Frame v2.

**Pass count:** 1 review pass; the reviewer made no edits and no task commit
exists.

**Residual findings and evidence:**

1. **P1 — sweep route/generation fence is incomplete.** `SweepBaseline`
   retains only input and response watermarks, not the admitted `SessionKey`,
   route generation, or admission set. A sweep started before tombstone and
   fresh REST re-admission can pass its old baseline after the route is reset,
   then emit a second tombstone for the live re-admitted session. A route
   bound after sweep start can likewise be treated as absent. This violates
   acceptance area 6 and can silently remove a live session.

2. **P1 — older detail after newer sweep is ambiguous but dangerous.**
   `can_commit_detail` fences newer detail, SSE input, prior detail, and
   tombstone ordering, but not a newer accepted sweep. The reviewer observed
   detail operation D1 committing after sweep S1 and moving the response
   watermark backward. The contract explicitly lists newer sweeps invalidating
   older sweep/list work, but also describes one operation sequence across
   SSE/detail/sweep as the stale-response barrier. The reviewer requests
   advisor/conductor adjudication rather than silently choosing a reading.

3. **P1 — tombstone cleanup contradicts quarantine.** The contract requires
   late SSE after a tombstone to trigger a fenced detail refresh and allows
   re-admission only after current REST proof. The implementation's
   `remove_session` deletes the route, after which late SSE cannot pass the
   fence and no REST re-admission can occur. The current test keeps the
   tombstoned route and therefore does not exercise cleanup. This is either a
   mapper lifecycle defect requiring retained quarantine state or a contract
   decision that immediate removal is intended; it is not deferrable.

4. **P2 — high-risk scenario evidence is incomplete.** Tests do not adequately
   cover sweep/re-admission races, routes admitted after sweep start, newer
   SSE invalidating sweep absence, detail-after-sweep ordering, repeated
   question success, conflicting duplicate starts, progress isolation, and
   failed/malformed REST preserving fence state. The reviewer says these
   omissions would not catch several internal watermark/token mutations.

**Contested views:**

- The reviewer classifies findings 1 and 3 as correct-now contract
  conformance failures; the conductor agrees.
- For finding 2, the reviewer says either add the cross-kind fence or document
  and test intentional detail precedence. The conductor sees a genuine
  design ambiguity because the literal acceptance bullets and the shared
  operation-sequence description point in different directions; no local
  implementation choice should settle it.
- Finding 4 is a correct-now evidence gap once the lifecycle/fence behavior is
  settled. None of the findings is a candidate deferral; each concerns
  supported workflows and silent corruption.

**Consequence and recoverability:** A stale sweep or detail response can
remove or regress a live session without a crash. Quarantine loss prevents
the supported proof-based re-admission path entirely. The fixes are local to
the private mapper and tests, but the precise operation precedence and route
lifecycle must be settled before implementation resumes.

**Hypothesis:** T06's decomposition is mostly sound, but the contract omitted
an explicit cross-kind ordering rule and did not define whether tombstone
publication removes the active route immediately or transitions it into a
quarantine record. The route/generation and regression-test repairs are
straightforward after those two policy points are fixed.

**Requested disposition:** adjudicate the cross-kind detail-vs-sweep
precedence and tombstone/quarantine lifecycle; state the exact contract and
Review Frame changes, if any, before the implementer takes a fix pass.
