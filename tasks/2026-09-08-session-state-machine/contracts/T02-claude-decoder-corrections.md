# T02 — Claude decoder corrections for the three dropped payload shapes

**Contract version** — 2 (re-cut: owns list was wrong at v1)

**Context** — goal: make the Claude hook-ingress decoder accept the three
captured Claude hook payload shapes it currently drops, per the now-amended
`docs/specs/dashboard/claude.md` R13/R14/R17 · who uses it: every later
Claude-adapter task in this run (T05's mapper) depends on these shapes being
decodable; the running agentgrid TUI depends on it in production · scale:
every Claude session using `AskUserQuestion` or any permission-gated tool
currently loses events at this boundary · criticality: load-bearing for T05
and for the run's supported workflows 1, 3, and 9 in the delivery profile —
a wrong fix here propagates into every downstream Claude task.

**Delivery profile** — `tasks/2026-09-08-session-state-machine/delivery-profile.md` version 1 · task override: none

**Boundaries** — owns: `crates/dashboard/src/claude/hook.rs`,
`crates/dashboard/src/claude/hook_tests.rs`,
`crates/dashboard/src/claude/wire.rs`,
`crates/dashboard/src/claude/wire_tests.rs`,
`crates/dashboard/src/claude/state.rs` (including committing that file's
existing uncommitted prose-only diff — verify it is prose/doc-comment only,
not a functional change, before folding it into this task's commit; if it
turns out to contain functional changes, stop and escalate rather than
committing unreviewed code as a doc change),
`crates/dashboard/src/claude/state_tests.rs` (mechanical type-signature
fixups only, tracking the `state.rs` field-type change — not new test
coverage; new coverage for the three shapes belongs in `hook_tests.rs`/
`wire_tests.rs`) · must not touch: any `docs/specs/` file (T01 owns those;
this task conforms to the spec text T01 commits, it does not further edit
it), `crates/dashboard/src/claude/DESIGN.md` (no task owns it this
milestone — leave uncommitted), `session_state/*` (does not exist yet; out
of this task).

**v1→v2 correction (conductor, 2026-09-08):** v1 named only `wire.rs` as the
decoder, on the mistaken assumption it does the raw-JSON parsing. It
doesn't — `hook.rs` parses the raw payload and is where all three drops
actually happen (`parse_permission_request`, `parse_notification`,
`parse_post_tool_use`); `wire.rs` only bounds-validates what `hook.rs`
already produced and never sees a payload `hook.rs` dropped. The fix is not
satisfiable inside the v1 owns list. `hook.rs`/`hook_tests.rs` added;
`state_tests.rs` added for the mechanical fixup only.

**Conventions** — project `CLAUDE.md`: keep module `CONTRACT`
(`GUARANTEES`/`EXPECTS`) blocks in sync with `DESIGN.md` and spec R-numbers;
all logs to stderr; core never sees raw wire format. `docs/specs/dashboard/
claude.md` R13 (fifteen-event allowlist), R14 (bound every value, never
retain raw JSON, never log rejected payloads), R17 (missing-terminal/expiry
is an accepted adapter-side limitation, not a bug to fix here). Build/verify:
`make build && make test && make clippy && make fmt` must pass.

**Skills to read and apply** — `code-quality`, `writing-unit-tests`

**Acceptance — done when**

- `PermissionRequest.tool_use_id` decodes when absent (`related_tool: None`
  downstream); no synthetic ID is invented.
- `Notification.message` decodes and is bounded per R14; a captured
  `message`-bearing `Notification` payload that currently fails to decode
  now succeeds.
- `PostToolUse.tool_response` decodes both string and object-valued
  payloads; an object value is bounded and serialized rather than passed
  through raw; malformed/oversized values are rejected the same way other
  R14 out-of-bounds values are, with a category-only `DecodeError`.
- The `CONTRACT` doc blocks in `hook.rs`, `wire.rs` (and `state.rs` if its
  guarantees change) reflect the corrected behavior.
- Fixture tests in `hook_tests.rs`/`wire_tests.rs` cover all three corrected
  shapes using the captured payloads referenced in
  `tasks/spikes/2026-09-08-question-tool-events.md`, plus the existing
  rejection-path tests (malformed JSON, missing fields, out-of-bounds
  values) still pass unchanged.
- A pre-existing correctness gap discovered incidentally in `state.rs`
  (an uncorrelated `PermissionRequest`'s write to `pending_tool_use_id` can
  clobber a different, already-correlated pending wait on the same
  session) is out of scope to fix here — it is a state-machine design gap,
  not a decoder shape — but must be logged to `deferred.md` with scenario,
  consequence, assumption, and promotion trigger, source task T02.
- `make build && make test && make clippy && make fmt` pass.
- Committed on `feature/session-state-machine`.

**Gate** — report-only (refine-loop)

**Dependencies** — T01 (specs this task conforms to must be committed
first; also avoids two tasks racing uncommitted edits to `state.rs`)

## Review Frame

**As of** — contract version 2

**Context** — Three dropped Claude payload shapes in `hook.rs` (not
`wire.rs` — v1 misidentified the decoder). Load-bearing for T05 and
delivery-profile workflows 1, 3, 9.

**Expectations** — Each corrected shape matches the captured payload from
the question-tool spike. No synthetic IDs. Object `tool_response`
bounded/serialized, not raw. Existing rejection tests unchanged. CONTRACT
blocks updated in `hook.rs`/`wire.rs`. Deferred items 1 and 2 are not
acceptance criteria — confirm absence, don't request addition. The
`state.rs` clobber gap is logged to `deferred.md`, not fixed.

**Depth** — Medium. Check capture-to-fixture fidelity in `hook_tests.rs`,
object bounding, `state_tests.rs` is mechanical-only, and `state.rs` diff
is prose-only. Don't expand into mapper logic (T05).
