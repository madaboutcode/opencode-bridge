# T2a — amend claude.md so the transcript boundary is stated, not contradicted

Gates T2. No code changes. Authoritative design: `../design.md`.

## Why this exists

`../design.md` (2026-09-16) designs a mechanism in which the Claude adapter
reads the session's own transcript file. `docs/specs/dashboard/claude.md`
(2026-09-05) forbids exactly that, explicitly and twice, and enforces it with a
test. The design was written without checking the spec. That is a design error,
not a spec error: the spec did its job. The boundary is being moved
deliberately, with the same rigor as the text it replaces.

The user has settled the substance — reading the session's JSONL transcript to
augment session facts is permitted. What is not settled, and what this task
must state precisely, is the new boundary: what may now cross, what still may
not, and which of the old rules' protections survive intact.

## The decision being written down

Two conflicts were found. They resolve differently.

**R13 / `PostModelSwitch` — no amendment.** The design listed `PostModelSwitch`
as a model source, but the transcript carries `message.model` on assistant
lines directly, so the hook is redundant. Drop it from the design instead of
widening the allowlist. R13's exclusion list and its stated reason stand
unchanged. Do not amend R13.

**R14 / R17 — amend.** `transcript_path` must now cross into the adapter, and
the adapter must open it. The amendment is narrow and must say so:

- `transcript_path` may cross on the events that need it, and the adapter may
  open it. Name the events rather than blanket-allowing the field.
- Only session metadata may be extracted: title, model identifier, and token
  counts. No message text, no tool input or output, no assistant or user
  content is read out of the transcript or retained from it.
- R17's substance survives and must be restated as surviving: still no
  discovery, still no replay, still no scanning for sessions agentgrid was not
  told about by a hook. A transcript is opened only for a session hooks already
  delivered. The capability remains discovery-less and replay-less.
- Say what a reader may conclude about *completeness* from a transcript read,
  which is nothing new — the transcript is read for facts about a known
  session, never to establish that a session exists.

## Reconcile while you are here

R14's table already lists `model` (label) as a permitted field on
`SessionStart`. There is separately a known-stale `SessionStart.model` parsing
path in the code that predates this work. Do not remove code. Do state, in the
spec, which source is authoritative for the model fact now that two exist, so
the next reader is not left to guess.

## Ownership boundary

May write: `docs/specs/dashboard/claude.md`, and `../design.md` (only to strike
`PostModelSwitch` from the source table and record the R14/R17 dependency).

May not write: any file under `crates/`. Not the enforcement test
(`hook_tests.rs:1341`) — it will contradict the amended spec by design, and
updating it is T2's job, done with the code it guards. Name it in your report
as a required follow-up so it is not lost.

## Settled constraints

- R-numbers are stable identifiers. Amend R14 and R17 in place, same numbers,
  updated text. Never renumber. Cite them the way the rest of the file does.
- Specs here describe consumer-observable behavior, never internals. The
  amendment says what may cross the boundary and what agentgrid may do with it
  — not how the adapter reads a file.
- Match the surrounding file's voice, structure, and scenario style. A reader
  must not be able to tell which paragraphs were added today.
- Read `docs/specs/CLAUDE.md` before writing. It governs this file.

## Evidence required

1. The exact before/after text of every changed passage, quoted.
2. A statement of which protections in the original R14/R17 survive the
   amendment unchanged, and which were deliberately given up.
3. A grep showing no remaining passage in the file contradicts the amendment —
   the old prohibition appears in more than one place.

## Escalate rather than decide

- Any second place in the spec, or in another spec under `docs/specs/`, that
  restates the prohibition and would need its own amendment.
- Any reading under which the narrow amendment above is not sufficient for the
  design's mechanism to be legal.
