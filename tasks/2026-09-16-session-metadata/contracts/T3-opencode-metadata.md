# T3 — opencode adapter: emit the same event from data it already has

Authoritative design: `../design.md`. Depends on T1. Independent of T2.

## Outcome owned

Phase P3: type `SessionInfo.tokens` (currently untyped `Value`) and emit
`SessionMetadataUpdated` carrying title, model and usage.

## Ownership boundary

May write: `crates/dashboard/src/opencode/`, `crates/opencode-client/src/opencode.rs`.
May not write: `session_state/`, `snapshot.rs`, `claude/`.

## Settled constraints

- No new fetching, no new polling, no file reading. `SessionInfo` already
  carries `title`, `cost` and `tokens` on responses the adapter already makes.
  If that turns out to be false, stop and report — it changes the design.
- Cost in dollars is out of scope and must not be surfaced (design "Out of
  scope"): the field reads 0 on this account's billing.
- This phase exists partly as a check that the event is genuinely harness-
  neutral. If making opencode emit it requires bending the event's shape, that
  is the finding — report it rather than bending the shape.

## Evidence required

1. `make build && make test && make clippy && make fmt`, with output.
2. A test that the event is emitted with usage mapped from a realistic
   `SessionInfo` payload, including which JSON keys map to which `Usage` field.
3. The actual shape of a real opencode2 `tokens` object, quoted from a live
   response or a captured fixture, with how you obtained it.

## Escalate rather than decide

- Any mismatch between opencode's token buckets and `Usage`'s fields — name the
  mismatch, do not invent a field or silently drop a count.
- The design says this phase is small. If it is not small, stop and report.
