# T09 — gate report

**Conformance:** yes — reviewer's explicit verdict: meets Acceptance 1–6.
**Calibration:** delivery profile version 1 · contract / Review Frame version 1
**Passes:** 1 — implementer built the corrected predicate
(`complete = sessions.len() < limit`, replacing `limit == 500 &&
cursor.is_none()`), two new/rewritten tests proving both the below-limit
(tombstone) and at-limit (no tombstone) cases at production `limit: 500`,
the `contracts/T06-opencode-mapper.md` wording correction, and self-caught +
fixed one pre-existing test (`capped_incomplete_sweep_preserves_a_quarantine_proof`)
that was only passing because of the old bug. Reviewer's independent pass
found no findings — clean on pass 1, no fixes required, no pass 2.

**Residuals:** none.

**Challenges:** none.
**Contested:** none.

**Foundation:** none.
**Deferred:** none — this was Correct-now per the delivery profile's Finding
Disposition, not deferred.
**Rejected:** none.
**Skipped:** none.

## Evidence

- Implementer: `d5f972a` on workspace branch `t09`
  (`/Users/ajeesh/Library/Application Support/workspace-manager/79671c27-t09`).
  Files: `crates/dashboard/src/opencode/mapper.rs`,
  `crates/dashboard/src/opencode/mapper_tests.rs`,
  `tasks/2026-09-08-session-state-machine/contracts/T06-opencode-mapper.md`.
  `make build/test/clippy/fmt` all pass (636 tests, 0 failed, 0 warnings).
- Independent reviewer (fresh `ask_opus`): verified the predicate against
  actual `mapper.rs` line numbers, confirmed both new tests exercise real
  production `limit: 500` (not a synthetic small limit that would mask the
  original bug), independently re-derived the quarantine-proof test's old-vs-
  new predicate values to confirm the rewrite is a genuine capped scenario
  rather than a weakened one, spot-checked ~15 pre-existing `limit: 1` tests'
  old/new predicate equivalence, diffed the T06 contract wording change
  against surrounding text to confirm no other acceptance language moved,
  and confirmed `git diff --stat` touches exactly the three owned files.

## Provenance note

The escalation that produced this task went through one factual correction:
I initially cited server-source evidence from `/Users/ajeesh/projects/oss/opencode`
(an unrelated open-source `opencode` v1 project) as confirming the server's
truncation behavior — wrong codebase; this product targets `opencode2`, a
closed binary with no local source. I retracted that claim to the advisor
before any contract was written on it. The contract's actual, sound basis is
this run's own pre-existing design doc
(`tasks/2026-09-08-session-state-machine.design.md` line ~807-808), which
already specified `len == 500` (the returned count) as the capped/incomplete
signal — T06's sealed contract carried this forward only as ambiguous
shorthand, and the implementation checked the wrong field. See
`decisions.md` for the full adjudication.
