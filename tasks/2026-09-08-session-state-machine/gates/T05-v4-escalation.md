# T05 v4 — escalation brief

**Area:** `claude/mapper.rs` and `mapper_tests.rs`; ID-bearing attention
correlation and native binding cleanup.

**Calibration:** delivery profile v1 · T05 contract / Review Frame v4.

**Pass count:** 2 review passes in substance: v3 review findings were fixed
in the v4 implementation pass; a fresh independent v4 review still found the
following above-line residuals. The reviewer made no edits and no task commit
exists.

**Residual findings:**

1. **High — ID-bearing `PermissionRequest` can correlate to the wrong tool.**
   When `tool_use_id` is present but has no exact private binding, the mapper
   falls back to `(prompt_id, tool_name)` matching. Contract v4 requires an
   ID-bearing event without an exact binding to remain top-level and
   uncorrelated. The fallback can attach a stale or mismatched request to a
   different open tool. Prompt-based correlation is allowed only when the
   `tool_use_id` is absent.

2. **Medium — terminal cleanup can leave stale bindings.** A `PostToolUse`
   carrying `agent_id` can route to a child while the tool began without
   `agent_id` on the top-level session. Cleanup keyed only by canonical target
   can leave the native `(session_id, tool_use_id)` binding behind, allowing a
   closed tool to participate in later prompt correlation. Cleanup must be
   keyed by native session and tool ID.

**Conformance:** The reviewer reports all other acceptance areas and full
verification passing. Areas 2 and 7 are partial/failing on these lifecycle
and correlation edges; area 9 is partial because the edges lack coverage.
No profile or Review Frame challenge was raised, and the findings are within
T05's owned mapper/test files.

**Disposition:** Both findings are supported-workflow correctness defects,
not deferrable. They are precise and local, but remain after the permitted
two-pass refine-loop budget. No third implementation pass is authorized
automatically.

**Requested advisor ruling:** confirm the exact native-ID-only behavior and
cleanup semantics, and whether the conductor may request an explicitly
authorized targeted third pass from the existing T05 implementer. Required
tests are an unbound ID-bearing permission that refuses prompt fallback and an
agent-id routing mismatch that still removes the native binding.
