# T05 v3 — escalation brief

**Area:** `claude/mapper.rs` and mapper tests, especially accepted-tool
binding lifecycle, concurrent human-wait behavior, and the evidence basis for
`prompt_id` correlation.

**Calibration:** delivery profile v1 · T05 contract / Review Frame v3.

**Pass count:** 1 review pass; the reviewer made no edits and no task commit
exists.

**Residual findings:**

1. **High — an accepted tool can lose its private binding.** The mapper only
   commits a pending binding when `transition.diagnostic.is_none()`. T03 can
   return `Diagnostic::OverlappingHumanWait` while accepting the tool start
   and keeping the tool open. The binding is then discarded, so later
   no-agent terminal or attention events can route top-level or remain
   uncorrelated. This conflicts with T05's guarantee that a binding exists
   after the registry accepts `ToolStarted`.

   The reviewer notes this state is the delivery profile's deferred
   concurrent-human-wait scenario. T05's v3 Review Frame excludes deferred
   items 1, 2, and 4, but not item 3, creating a calibration tension.

2. **High — required successful AskUserQuestion integration evidence is
   missing.** Tests cover failed completion and ordinary `PostToolUse`, but do
   not start `AskUserQuestion`, map successful `PostToolUse`, observe
   `ToolFinished(Succeeded)` through a local T03/T04 reducer, and verify the
   correlated wait and private binding clear.

3. **Profile/evidence challenge — `prompt_id` capture provenance conflicts.**
   The delivery profile and decisions claim captured `prompt_id` evidence for
   the no-ID join, while the cited spike's real Claude `PermissionRequest`
   and `Notification` records appear without `prompt_id`. The profile/decision
   position is that optional `prompt_id` is captured evidence and unique
   correlation is supported; the capture position weakens that release claim.
   This is not a mapper code defect by itself, but it is a material challenge
   to supported workflow 9 and must not be silently ignored.

**Contested views:**

- The reviewer classifies the lost-binding path as release-relevant unless
  concurrent human waits are explicitly below the frame's acceptance line.
  The conductor agrees the guarantee is literal but will not silently promote
  the already-approved concurrent-wait posture or silently defer a contract
  violation.
- The missing success integration test is correct-now and uncontroversial.
- The reviewer challenges the profile/decision evidence basis; the conductor
  cannot adjudicate a material release-profile challenge alone.

**Consequence and recoverability:** In the concurrent-wait scenario, a real
open tool can lose the exact binding needed for later correlation. The missing
test weakens proof of the supported successful question workflow. If the
`prompt_id` evidence is not actually captured, the supported-workflow claim
must be narrowed or the evidence source corrected. The code/test repairs are
local, but the profile/frame disposition must be settled first.

**Hypothesis:** T05's Review Frame was not calibrated against deferred item 3,
and the profile's capture citation may have conflated an intended optional
field with an observed field. The mapper guarantee and test can be repaired
after the advisor decides whether item 3 remains out of scope and whether the
profile needs a factual correction or user approval.

**Requested disposition:** adjudicate (a) concurrent-wait binding behavior and
frame calibration, (b) the missing success integration test, and (c) the
`prompt_id` evidence/profile challenge. State whether T05 needs contract/frame
v4, a profile change requiring user approval, or a targeted fix under v3.
