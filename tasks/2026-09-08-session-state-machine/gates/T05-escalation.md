# T05 — escalation brief

**Area:** `crates/dashboard/src/claude/hook.rs`, `wire.rs`, the new Claude
mapper boundary, and the excluded legacy consumer `claude/state.rs`.

**Calibration:** delivery profile v1 · T05 contract / Review Frame v2.

**Residual finding:** The sealed contract requires adding bounded `prompt_id`
fields to the `ClaudeEvent` variants `PermissionRequest`, `Notification`,
`PreToolUse`, and `PostToolUse`. Those enum-shape changes make existing
exhaustive matches in the explicitly excluded `crates/dashboard/src/claude/state.rs`
fail compilation. The T05 implementer made no edits and reported that
`cargo check -p dashboard` passes only with the unchanged pre-T05 code.

**Pass count:** 0 — implementation stopped at the contract boundary; no
reviewer was spawned and no task commit exists.

**Evidence and consequence:** The current `state.rs` has exhaustive matches
over the affected `ClaudeEvent` variants (confirmed at the `PreToolUse`,
`PostToolUse`, `PermissionRequest`, and `Notification` match sites). Adding
the required fields is a certain compile break unless those matches add
structural `..` patterns or otherwise account for the new fields. Without the
fields, T05 cannot consume the captured `prompt_id` correlation fact. This is
release-critical for the supported Claude no-ID attention workflow, not a
speculative edge case. The compatibility repair appears narrow and reversible,
but the contract expressly assigns old-state removal to T07 and forbids T05
from touching `state.rs`.

**Contested views:**

- **Implementer:** the contract is unsatisfiable as sealed; satisfying it
  requires changing excluded `state.rs` patterns (for example with `..`).
- **Conductor:** agrees that this is a contract/decomposition seam, not an
  implementation defect. A narrow compile-compatibility change may be the
  smallest repair, but it must be explicitly authorized and bounded by the
  advisor; T05 must not silently widen its owns list.

**Hypothesis:** T02's decoder type is still consumed by the pre-migration
legacy reducer. M2 sign-off confirmed the new mapper needs `prompt_id`, but
the decomposition did not account for the legacy consumer's exhaustive
patterns. The likely correction is either (a) authorize a narrow, semantic
no-op compatibility edit to `state.rs` and its affected tests, or (b) redesign
the decoder/mapper seam so `prompt_id` can remain adapter-private without
changing the shared `ClaudeEvent` shape. The advisor should choose; no third
implementation attempt should start before that decision.

**Requested disposition:** adjudicate as **Contract ambiguous** versus
**Decomposition flaw**, name the exact allowed file set and refreshed Review
Frame if work resumes, and state whether the legacy compatibility edit is
preserve-foundation or deferred. 
