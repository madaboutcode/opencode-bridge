# T02 — independent gate report

**Reviewer:** independent fresh reviewer agent (Opus), spawned by runner-t02
**Calibration:** delivery profile version 1 / contract version 2 / Review Frame version 2
**Skills applied:** `code-quality`, `writing-unit-tests`
**Passes:** 1 — clean on all code changes; one acceptance-criterion gap (deferred.md entry missing)
**Verdict:** pass with one administrative remediation required (see finding 1 below)

**Correction note (conductor, 2026-09-08):** the loop first produced and
committed (`19eb58e`) a gate report authored against stale contract v1 /
Review Frame v1, which disposed the state.rs clobber gap as covered by
existing deferred item 2. This report — authored fresh against v2 by an
independent reviewer — superseded it and correctly flagged finding 1 below.
Escalated to the advisor, who confirmed the clobber gap is distinct from
item 2 and requires its own entry (see `decisions.md`, "T02 escalation:
gate calibration and clobber-gap disposition"). That entry has now been
added to `deferred.md`. No other remediation was needed — implementation,
fixture tests, and all other acceptance criteria were correct from the
first pass.

## Acceptance criteria conformance

### 1. PermissionRequest.tool_use_id decodes when absent -- PASS

`tool_use_id` changed from `String` to `Option<String>` in `ClaudeEvent::PermissionRequest` (hook.rs line 301). Hook parser calls `read_optional_label` (hook.rs line 777). Wire decoder's `validate_bounds` arm uses `.as_ref().map_or(true, ...)` (wire.rs lines 226-231). State.rs writes the value through directly (`tool_use_id.clone()`, line 415) -- no synthetic ID. Fixture tests: `permission_request_accepts_absent_tool_use_id` (hook_tests.rs), `permission_request_without_tool_use_id_decodes` and `permission_request_with_tool_use_id_still_decodes` (wire_tests.rs). `tool_use_id()` accessor correctly returns `tool_use_id.as_deref()` for this variant (hook.rs line 416).

### 2. Notification.message decodes and is bounded per R14 -- PASS

Hook parser reads `raw.get("message")` (hook.rs line 824). Serde alias `#[serde(alias = "message")]` on `notification_message` field (hook.rs line 323) handles the wire-decode path. Test `notification_round_trips_type_and_message` uses the real field name `"message"`. Test `notification_requires_message_but_not_type` explicitly verifies that a payload carrying only the old key `notification_message` is rejected as malformed (hook_tests.rs lines 599-605). Bounding is via `read_required_text` which applies `bounded_text`.

### 3. PostToolUse.tool_response decodes string and object -- PASS

New `read_tool_response` (hook.rs lines 663-672) accepts `Value::String` (bounded directly) and `Value::Object` (serialized via `serde_json::to_string` then bounded, identical pattern to `read_tool_input`). All other JSON types rejected as `MalformedInput`. Test `post_tool_use_accepts_an_object_tool_response` uses `{"answers":{"Pick one":"Delta"}}` matching the spike's captured shape. Wire round-trip test `post_tool_use_object_tool_response_round_trips_as_serialized_text` confirms the full hook-to-envelope-to-wire path.

### 4. CONTRACT doc blocks updated -- PASS

- `wire.rs` CONTRACT (lines 36-41): documents `PermissionRequest.tool_use_id` optionality with correct semantics.
- `hook.rs` CONTRACT: unchanged -- the existing GUARANTEES text at lines 46-50 ("A field marked '(bounded)' ... tool_response ...") and lines 51-55 ("A short opaque label ... tool_use_id ...") already cover the corrected behavior because `tool_response` was already listed as bounded and `tool_use_id` was already listed as a label. The optional/required distinction is documented in the code-level comments on the parser functions and the type definition. Adequate.
- `state.rs` doc comments: lines 72-93 document the optional `tool_use_id` handling and the known clobber limitation.

### 5. Fixture tests cover all three corrected shapes -- PASS

Hook-level: `permission_request_accepts_absent_tool_use_id`, `permission_request_rejects_an_oversized_tool_use_id`, `post_tool_use_accepts_an_object_tool_response`, updated `notification_round_trips_type_and_message`, negative test for old field name. Wire-level: `real_payload_shape_fixtures` module with four tests covering all three shapes plus regression for present `tool_use_id`. Existing rejection-path tests pass unchanged.

### 6. state.rs clobber gap logged to deferred.md -- NOT MET

The v2 contract requires: "must be logged to `deferred.md` with scenario, consequence, assumption, and promotion trigger, source task T02." The clobber scenario (a no-ID `PermissionRequest` overwrites a different, already-correlated `pending_tool_use_id` from `AskUserQuestion`'s `PreToolUse`) is documented in `state.rs` doc comments (lines 72-93) but is NOT present in `deferred.md` as a distinct entry. The existing deferred item 2 ("Uncorrelated Claude permission resolution") describes the general resolution problem but does not name the specific clobber of an already-correlated wait, does not cite source task T02, and predates the capture that established this gap.

**Remediation required:** Add a deferred entry for the clobber scenario with scenario, consequence, assumption, promotion trigger, and source task T02.

### 7. state_tests.rs is mechanical-only -- PASS

Two changes in `state_tests.rs`: `tool_use_id: tool_use_id.to_string()` became `tool_use_id: Some(tool_use_id.to_string())` in both `permission_request` (line 172) and `permission_request_with_input` (line 195). Type-signature tracking only. No new test logic.

### 8. state.rs diff is prose-only (except the functional line) -- PASS

Doc-comment additions (23 lines documenting the clobber limitation) and language cleanup (6 lines in the Notification/HUMAN_ANSWER_TOOL_NAMES comments) are prose. One functional change: `Some(tool_use_id.clone())` to `tool_use_id.clone()` (line 415) -- correct, since the type changed from `String` to `Option<String>`.

### 9. make build / test / clippy / fmt -- PASS

523 unit tests + 20 integration tests pass. Clippy clean. (Verified by reviewer.)

## Capture-to-fixture fidelity

Spike document (`tasks/spikes/2026-09-08-question-tool-events.md`) records:
- Step 4: `PermissionRequest` "no `tool_use_id`" -- matched by absent-ID fixture.
- Step 5: `Notification` "text field is named `message`" -- matched by `("message", ...)` in tests.
- Step 7: `PostToolUse` "object-valued `tool_response`" with `answers: {...}` -- matched by `serde_json::json!({"answers": {"Pick one": "Delta"}})`.

All three fixtures faithful to captured evidence.

## Deferred items confirmed absent from implementation

1. **Question-tool failure/cancellation** -- spike says "AskUserQuestion cancellation/failure was not captured in this run." Not implemented. Doc comment flags the limitation.
2. **Uncorrelated permission resolution** -- documented in `state.rs` as known limitation, not fixed.

Neither deferred item appears in the implementation code.

## Findings

| # | Severity | Item |
|---|----------|------|
| 1 | Administrative | `deferred.md` entry for the `state.rs` clobber gap is missing (v2 acceptance criterion). The gap is documented in code comments but not in the project's deferred log with the required fields (scenario, consequence, assumption, promotion trigger, source task T02). The committed gate report was written against v1; this report supersedes it at v2 calibration. |

No correctness, structural, or test-quality findings on the code changes themselves.
