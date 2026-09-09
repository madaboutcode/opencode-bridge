# Question-tool event capture — 2026-09-08

## Scope

This spike records real interactive question-tool runs from OpenCode2 and
Claude Code. It exists to replace fixture-based assumptions with observed wire
payloads.

Working captures are under
`tmp/2026-09-08-question-tool-capture/`. The OpenCode run used agent `luna`
with model `openai/gpt-5.6-luna`; the Claude run used Claude Code 2.1.263 with
a temporary hook configuration. No global Claude configuration was changed.

## OpenCode2

Raw stream:
`tmp/2026-09-08-question-tool-capture/raw-opencode-luna-sse.txt`

Session: `ses_f7e528e7bffeOGiO1z1RxjSsH7`

Observed sequence:

1. `session.execution.started`
2. `session.step.started`, identifying agent `luna` and model
   `openai/gpt-5.6-luna`
3. `session.tool.input.started`
   - `id: call_khlSRdPhLPCmxiWkicI93trr`
   - `name: question`
4. `session.tool.input.ended`
   - same call ID
   - `text` is the JSON-encoded question input
5. `session.tool.called`
   - same call ID
   - structured `input.questions`
6. `form.created`
   - separate form ID
   - `metadata.kind: question`
   - `metadata.tool.id` contains the same tool-call ID
7. User selected Beta.
8. `form.replied`
   - form ID and session ID
   - `answer: {"q0":"Beta"}`
9. `session.tool.success`
   - same tool-call ID
   - text content reports the selected answer
   - `metadata.answers: [["Beta"]]`
10. `session.step.ended` with `finish: tool-calls`
11. A new assistant step emitted final text and ended with `finish: stop`.
12. `session.execution.succeeded`

### OpenCode conclusions

- The question tool has an exact call ID from input start through success.
- `form.created` explicitly links the UI form to that call ID.
- `form.replied` identifies the form rather than the call, but the immediately
  following `session.tool.success` identifies the original call.
- A matching `session.tool.success` is sufficient evidence to close the open
  question tool and its correlated human wait.
- The dashboard currently ignores `form.*` and `session.tool.success`; this is
  an implementation gap, not a wire-data gap.
- Cancellation/dismissal was not captured in this run.

## Claude Code

Raw hook records:
`tmp/2026-09-08-question-tool-capture/claude-hook-stdin/`

Session: `47a3fbb7-5349-4850-9f29-16e36cdaea24`

Observed sequence:

1. `SessionStart`
2. `UserPromptSubmit`
3. `PreToolUse`
   - `tool_name: AskUserQuestion`
   - `tool_use_id: toolu_014KUtEwpZjxYgw8Y5FM5gmK`
   - `prompt_id: b8e057d4-5f77-4b6d-aea4-ced73617b456`
   - structured `tool_input.questions`
4. `PermissionRequest`
   - same question input
   - no `tool_use_id`
   - same `prompt_id` as `PreToolUse`
5. `Notification`
   - `notification_type: permission_prompt`
   - text field is named `message`
   - same `prompt_id` as `PreToolUse`
6. User selected Delta.
7. `PostToolUse`
   - same tool-use ID as `PreToolUse`
   - same `prompt_id` as `PreToolUse`
   - both `tool_input` and object-valued `tool_response` include
     `answers: {"Which Claude capture label should I use?":"Delta"}`
8. `Stop`
9. `SessionEnd` after `/exit`

### Claude conclusions

- `AskUserQuestion` has an exact ID-correlated start and successful terminal.
- The raw hook receipts also carry one bounded `prompt_id` across the
  `PreToolUse`, no-ID `PermissionRequest`, `Notification`, and `PostToolUse`
  records. The raw files under
  `tmp/2026-09-08-question-tool-capture/claude-hook-stdin/` are the evidence
  for this optional field; the concise sequence above previously omitted it.
- The wait can be created from `PreToolUse` with that ID and cleared by the
  matching `PostToolUse`.
- The intervening `PermissionRequest` has no direct `tool_use_id`, but its
  captured `prompt_id + tool_name` uniquely identifies the open question tool
  and is therefore correlatable by the mapper. If that pair is absent or
  ambiguous, the signal remains uncorrelated and must not replace an already
  correlated AskUserQuestion wait.
- `Notification` again proves the real text field is `message`.
- `PostToolUse.tool_response` is again an object, confirming that the current
  string-only parser rejects a real successful completion.
- AskUserQuestion cancellation/failure was not captured in this run.

## Design impact

The shared state machine may now implement this evidence-backed rule:

> A successful tool terminal closes the matching open tool and clears the one
> active human wait only when that wait carries the same tool ID.

This rule is proven for successful OpenCode `question` and Claude
`AskUserQuestion` calls. It does not authorize clearing uncorrelated permission
or notification waits, and it does not establish cancellation/failure shapes.
