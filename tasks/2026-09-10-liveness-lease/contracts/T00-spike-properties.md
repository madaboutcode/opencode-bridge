# T00 — Spike properties inventory

**Contract version** — 1

**Context** — goal: produce a reviewable, durable inventory of every property
actually proven by the two Hypothesis spikes, so later reviewed tasks (T01-T04)
have a written, advisor-approved test-coverage authority instead of the source
plan's prose count (which a `grep PROVEN` already showed is wrong: 12/5 found
against the plan's claimed 13/2) · who uses it: the advisor (writes Review
Frames citing property ids), and every reviewer on T01-T03 (checks Rust test
coverage against named ids) · scale: one document, read repeatedly for the
rest of the run · criticality: high consequence, fully reversible — it gates
nothing by existing, but every later release-bar claim ("every property has a
test") is only as good as this list.

**Delivery profile** — `tasks/2026-09-10-liveness-lease/delivery-profile.md`
version 2 · task override: none.

**Boundaries** — owns: `tasks/2026-09-10-liveness-lease/spike-properties.md`
(create) · must not touch: `spikes/spike_claude_invariants.py`,
`spikes/spike_opencode_lease.py` (read-only source of truth — do not edit
them), any file under `crates/`, `PLAN.md`, `delivery-profile.md`, any other
file under `contracts/` or `gates/`.

**Conventions** — read-only/analysis task, touches no Rust — no build/test/
lint gate applies to this task itself. Repo `CLAUDE.md`'s spec convention
("R-numbers are stable identifiers — cite them in code comments, never
renumber") is the model for this document's own ids: once assigned, a
property id is never reused or renumbered, even if a later pass finds it was
a duplicate or misread.

**Skills to read and apply** — none beyond careful reading; this is not a
spec, design doc, or code artifact.

**Acceptance — done when** — `spike-properties.md` exists at the run dir and:
- Every distinct property the two spike files actually prove (locate every
  `PROVEN`-labeled assertion and the property/scenario it closes) has one
  entry: a stable id (e.g. `CLAUDE-INV1`, `OC-P1`), the property's behavioral
  assertion stated in plain English (not Python), which harness it belongs to
  (Claude/opencode), which of this run's milestones owns implementing it
  (M1 shared core, M2 Claude-adapter, M3 opencode-adapter — read
  `tasks/2026-09-10-liveness-lease/PLAN.md`'s Milestones section to classify),
  and the source design plan's own wording for it where the plan names that
  property (quote, don't paraphrase).
- A dedicated section lists, explicitly and separately: (a) any spike-proven
  property the source design plan's prose never mentions or names, and (b) any
  property the source plan names/describes that the spike file does not
  actually prove (no matching `PROVEN` assertion). Do not silently reconcile
  either gap — state it as a finding for the advisor to judge.
- The total count is stated and compared against the source plan's claimed
  "13 and 2" — state the actual counts found and do not adjust the document to
  match the plan's claim.

**Gate** — artifact-read (bare). The advisor reviews this document directly
(not the spike code) before M1's Review Frame is written.

**Dependencies** — none.
