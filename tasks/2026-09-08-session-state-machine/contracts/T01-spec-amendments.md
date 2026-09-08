# T01 — Verify and commit the spec-amendment diff

**Contract version** — 1

**Context** — goal: verify the already-drafted, uncommitted spec-amendment
diff correctly applies the 7 amendments in design.md §10, fix any defect
found, and commit it · who uses it: every later task in this run reads
`docs/specs/` as ground truth, plus human readers of the specs · scale: 6
spec files + 2 index files · criticality: docs only, no runtime behavior;
fully reversible by `git revert`, but a wrong or incomplete amendment
misleads every downstream contract that cites these specs.

**Delivery profile** — `tasks/2026-09-08-session-state-machine/delivery-profile.md` version 1 · task override: none

**Boundaries** — owns: `docs/specs/dashboard/overview.md`,
`docs/specs/dashboard/visuals.md`, `docs/specs/dashboard/client.md`,
`docs/specs/dashboard/claude.md`, `docs/specs/dashboard/interactions.md`,
`docs/specs/dashboard/layout.md`, `docs/specs/CLAUDE.md`,
`docs/specs/README.md` · must not touch:
`crates/dashboard/src/claude/state.rs` (T02 owns it, including its own
existing uncommitted prose diff — do not commit it from here),
`crates/dashboard/src/claude/DESIGN.md` (not a spec file; leave uncommitted
for now, no task owns it in this milestone), anything under `docs/design/`
or `tasks/` (process artifacts, no task commits these).

**Conventions** — `docs/specs/CLAUDE.md`: invoke the `writing-specs` skill
before editing any spec; R-numbers are stable, never renumbered, only
superseded-in-place; every requirement keeps its co-located
`Given/When/Then`; unresolved questions get `[REVIEW: ...]`, never silently
resolved; specs describe consumer-observable behavior only, never
implementation. Build/verify: `make fmt` (specs are markdown, no build/test
target applies to this task).

**Skills to read and apply** — `writing-specs`

**Acceptance — done when**

- Each of the 7 amendments in design.md §10 is traceable to the specific
  spec file/R-number the item names, and the diff's wording matches what
  that item requires (not paraphrased into a different behavior).
- No duplicate content was introduced by the drafting pass — in particular,
  `docs/specs/dashboard/interactions.md`'s table of contents currently has
  a duplicated "Quota band controls — R8.2" line; remove the duplicate.
- `docs/specs/CLAUDE.md` and `docs/specs/README.md`'s file-coverage tables
  match the actual R-number ranges each spec file now covers.
- Every touched requirement retains a co-located `Given/When/Then`.
- `make fmt` produces no further diff on the owned files.
- The diff is committed on `feature/session-state-machine`.

**Gate** — artifact-read (bare)

**Dependencies** — none
