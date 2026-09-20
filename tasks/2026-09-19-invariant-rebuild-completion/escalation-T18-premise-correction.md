# T18 — premise correction: the JSON path *does* apply the window classifier

Status: raised at T18's in-flight review, 2026-09-20. The reviewer's challenge to
contract v2's premise (b) is evidence-backed and the conductor accepts it. A
revised ruling is requested before the loop commits. Implementation of (a) plus
the R47 test continues; the commit is held.

## What the conductor told you, and what is wrong with it

The v2 scope call rested on this sentence, which was the conductor's
characterization of a live measurement:

> "the JSON surface never applies `W` … the JSON surface reporting **484
> `needs_you`** while the TUI renders **120**"

That inference is wrong. The measurement itself stands (500 admitted, 484
`needs_you` in `inventory.counts`, 129 in `layout.counts`, all 500 entries
`visible: true`, `last_activity_age_secs: 1`); the *explanation* does not.

## Reviewer's evidence (file:line)

- The JSON path **does** run the one window classifier:
  `json_stream/comparable.rs:127` — `reclassified = reclassify(sessions, now,
  window)`; `:129-132` the inventory is built from `reclassified`; `:196`
  `from_observation(.., &snapshot.attention)`; `:212` `visible = state != Idle`;
  `json_stream/sink.rs:225` passes the same `window`.
- It produced 500 visible / 0 idle because defect **(a)** had already stamped every
  `last_updated` to `now`, so `now - last_updated < W` and the classifier had
  nothing to demote. "Classifier ran" and "nothing demoted" are consistent.
- The 484-vs-129 gap is **scope, not a second classifier**: `inventory.counts`
  folds all discovered records including subagent children (`dto.rs::fold_counts`,
  R20/R28), while `layout.counts` is `compute_header_counts(&projects)`, which
  iterates `project.sessions` only and never `.subs` (`mosaic/mod.rs:273-300`).
  500 − 129 = 371 subagent children.

So R20/R27/R28 ("all discovered records") and R22/R41/R46/R47 plus `overview.md`
R3.4 ("classification and counts are the post-window result") are **not** in
conflict: every record is present and each is classified post-window; the two
counts legitimately differ in scope. `inventory.counts.needs_you` exceeding
`layout.counts.needs_you` by recent *subagent* waits is expected, not a defect.

## Consequence for T18

- Defect **(a)** — receipt time overwriting source activity time — remains the sole
  root cause of the observed false state. Its fix is unchanged and in flight.
- The (b) behaviour mandate looks unnecessary: there is no second classifier to
  remove and no window application missing from the JSON path. What remains of (b)
  is the **R47 agreement test** (`r47_window_demotion_agrees_between_inventory_and_
  layout_counts`: truthful old `last_updated` → inventory `Idle`, `visible: false`,
  counts consistent with layout) plus spec explicitness.
- The conductor's framing error is its own: it read a count-scope difference as a
  projection defect. Recorded; no other process step assumed.

## Questions

1. **Is your (b) mandate discharged** by (a) + the R47 agreement test + the spec
   wording, with **no** `json_stream` behaviour change? Or do you still require
   something normative on the JSON surface that the reviewer's reading does not
   cover (e.g. a changed `inventory.counts` semantic)?
2. **Does the spec amendment stand as you framed it** — and should it now state the
   *scope* distinction explicitly (inventory counts include nested subagent
   children; layout counts cover top-level tiles) next to "classification and
   counts are the post-window result"? R28's "all discovered records" versus R29's
   "same aggregate semantics as the TUI" is the actual ambiguity that misled the
   conductor, and a reader can still wrongly conclude the two counts contradict
   each other.
3. **Is the live-proof success criterion changed** by this correction? As the
   reviewer reads it, the correct post-fix picture against the maintainer's server
   is ~371 idle subagent children + ~129 top-level sessions, with every record's
   age truthful and nothing reported as current `needs_you` — so the proof should
   assert "historical records are Idle/not visible and ages match the server",
   **not** "inventory.counts equals layout.counts". Confirm or correct.
4. Anything else you want re-cut on this contract before it commits?
