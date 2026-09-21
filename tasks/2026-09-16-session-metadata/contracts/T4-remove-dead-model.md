# T4 — remove the dead `SessionStart.model` path

## Why

`SessionStart.model` is parsed (`hook.rs`), stored on the record, and
validated on the wire (`wire.rs`) — and never read by anything. The session's
model fact now comes from the transcript fold
(`mapper.rs`, `self.transcripts.model(target)`). The hook field is dead: it
crosses the privacy boundary and is retained in memory for no consumer, which
R14's own "answers one of three questions" test argues against.

## Outcome owned

The field and every trace of it are gone from code, tests, and spec, and the
spec no longer describes behaviour that does not exist.

## Ownership boundary

May write: `crates/dashboard/src/claude/`, `crates/dashboard/tests/claude_*.rs`,
`docs/specs/dashboard/claude.md`.

May not write: anything else. In particular do not touch `session_state/`,
`snapshot.rs`, `opencode/`, or the transcript modules — the transcript-derived
model fact stays exactly as it is.

## Spec passages that go stale (all in `docs/specs/dashboard/claude.md`)

Find them yourself and confirm this list is complete; it is what I found, not
necessarily all there is.

1. R14's field table, `SessionStart` row — currently lists `model` (label).
2. R14's "(label)" classification list — currently names `model`.
3. R14's amendment paragraph states that where the transcript's `message.model`
   disagrees with "the `model` field `SessionStart` already carries", the
   transcript wins. With the hook field gone there is nothing to disagree with;
   that precedence sentence must go or be restated as "the transcript is the
   only source", whichever reads more native.
4. Anything in R13's history/changelog that justified admitting the field.

R-numbers are stable: amend in place, never renumber. Match the file's voice.
State the reason alongside the change, as the surrounding text does.

## Evidence required

1. `make build && make test && make clippy && make fmt`, with output.
2. Every deleted test or changed assertion named, with its reason. Deleting a
   test that only existed to prove the dead field round-trips is correct;
   deleting one that also guarded something still true is not.
3. A grep showing no `SessionStart`-related `model` reference survives in code
   or spec.
4. Confirmation that the transcript-derived model still works — the existing
   tests covering it must still pass, unmodified.

## Escalate rather than decide

- Any consumer of `SessionStart.model` you find that I missed. If one exists,
  the field is not dead and this task is wrong — stop and say so.
- Any test where the model field is entangled with a guarantee that survives.
