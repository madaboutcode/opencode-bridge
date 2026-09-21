# T2 — Claude adapter: read the transcript, emit the event

Authoritative design: `../design.md`. Read it, especially rules 3, 4 and 5 and
the "Placement" section. Depends on T1 (the event and `Usage` already exist).

## Outcome owned

Phase P2: the Claude adapter learns title, model and usage from its own
transcript files and emits `SessionMetadataUpdated`. Contained entirely within
`crates/dashboard/src/claude/`.

## Ownership boundary

May write: `crates/dashboard/src/claude/` only, plus that module's `DESIGN.md`
and `CONTRACT` blocks.

May not write: `session_state/`, `snapshot.rs`, `opencode/`. If P2 appears to
need a change in the shared layer, that is an escalation — it means T1's event
shape is wrong, which affects T3 too.

## Settled constraints

- The design names two mechanisms and requires them separable and separately
  testable: (a) reading forward over an append-only file and detecting rewrite,
  which is a question about bytes and knows nothing about JSON or sessions;
  (b) decoding one line into facts, a pure function over bytes. Keep them apart.
- Rule 3: fold per `message.id`. Per-line summing inflates real totals 1.65x-2.67x.
- Rule 4: emit subagent metadata at/after `SubagentStart`, never at stop. The
  child transcript path is derived, not delivered — the design gives the shape
  and says it was verified against two concurrent subagents.
- Rule 5: parent usage includes dead children's last-known totals.
- `mapper.rs`'s `DOES NOT: Parse transcripts` line and `mod.rs`'s "never reads
  transcripts" line are now false. Update them; do not leave them contradicted.
- File reading is private wiring, the same status as parsing stdin JSON in the
  hook listener. It must not become a concept anything outside `claude/` names.

## Evidence required

1. `make build && make test && make clippy && make fmt`, with output.
2. Acceptance criterion 4 requires a real synthetic rewrite test: create a temp
   file, append, then truncate / replace with a shorter file / swap the inode,
   and assert recovery of correct totals. A mocked reader does not satisfy this —
   the behaviour under test is the file's, not the mock's.
3. A test proving the per-`message.id` fold is not inflated by the multi-line-
   per-message duplication, using a fixture that actually contains the
   duplication.
4. A test for the parent-includes-dead-children rollup.
5. Transcript growth alone does not renew the lease (rule 2, observed from this
   side).

## Escalate rather than decide

- Any need to change the shared event shape or the reducer.
- Any transcript structure that contradicts the design's "Verified facts"
  section — re-verify rather than trust, and report the contradiction.
- Compaction behaviour is explicitly unverified. If you find evidence either
  way, report it; do not silently design around a guess.

## Spec position (settled 2026-09-16, before this task starts)

`docs/specs/dashboard/claude.md` previously forbade everything this task does.
It was amended deliberately, and the amended text — not this contract — is
authoritative. Read R14 and R17 before writing code. What they now say:

- `transcript_path` crosses on exactly `SessionStart` and `SubagentStart`, and
  the adapter may open it. On every other event it is still discarded.
- `agent_transcript_path` still never crosses, on any event, including
  `SubagentStop` where it actually appears on the wire. Do not reach for it.
- Only three facts may be extracted: title, model identifier, token counts. No
  message text, tool input, tool output, or assistant/user content is read out
  of a transcript or retained from it.
- `transcript_path` is bounded at 4096 UTF-8 bytes as a `(path)`, not 256 as a
  label. Over the bound, **the field is dropped and the event is still
  delivered** — the session still appears with no transcript-derived facts. A
  `transcript_path` is **never truncated**: a truncated path names a different
  file or no file, and must never be opened.
- Where the transcript's `message.model` disagrees with `SessionStart`'s
  `model` field, the transcript wins — the hook's value is a one-time snapshot
  and does not reflect a mid-session switch.
- R13 was **not** amended. `PostModelSwitch` stays excluded and was struck from
  the design; the model comes from the transcript. Do not add a hook event.
- Reading a transcript never establishes that a session exists. It augments
  facts about a session hooks already delivered. R17's discovery-less and
  replay-less properties are unchanged and must stay true.

## Code the amendment left stale — yours to fix, with the code it guards

- `crates/dashboard/src/claude/hook_tests.rs:1341`,
  `transcript_paths_never_survive_any_event_kind` — asserts across all 15 event
  kinds that transcript paths never survive. Now false for `transcript_path` on
  two of them, still true for `agent_transcript_path` on all 15. Do not delete
  it: split it, so the surviving half still guards what is still prohibited.
  Losing that guard would be a worse outcome than not doing this feature.
- `crates/dashboard/src/claude/mod.rs:61` — CONTRACT line saying the adapter
  "never reads transcripts".
- `crates/dashboard/src/claude/mapper.rs:51` — CONTRACT `DOES NOT` line
  "Parse transcripts, retain raw JSON, expose Claude fields to shared state".

Each must end up describing the amended boundary, including what is still
forbidden. A CONTRACT block that merely deletes the old prohibition is wrong.
