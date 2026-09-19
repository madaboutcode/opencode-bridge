# T13 pass-2 escalation — the checker's first pass races the initial resync

**Status:** open, 2026-09-19. Raised at T13's refine-loop pass 2 (contract v2,
frame v2, delivery profile v1). No commit; the implementer stopped per the
pass-2-residual rule.

## Calibration

Delivery profile v1 (with its approved amendment) · contract T13 **v2** ·
Review Frame **v2** (advisor). Passes: 2 (pass 1 produced the cold-start P1 that
became v2; pass 2 verified v2 and found this residual).

## Above the line (the escalation)

**The divergence checker's first pass races the initial-connection resync.** The
checker is spawned concurrently with the SSE loop, its comparison baseline is
empty at launch, and the initial resync admits sessions only after probing all of
them — so the checker's first comparison can observe freshly-admitted or
not-yet-established state and emit **false `UNDER-REPORT`** lines on every
startup.

Consequence: the instrument would report divergence that does not exist, at
launch, every time. Worse for the milestone: during Ajeesh's observation window a
launch would manufacture exactly the class that blocks T14 (PLAN rollback trigger
1 — any single under-reporting instance blocks deletion), so a false positive
here can stall the milestone on a phantom, and a real one can hide among phantoms
nobody trusts.

## Below the line (uncontested, being fixed in parallel, not part of this ruling)

- No test pins that the checker writes nothing to stdout (behavior 4 / criterion
  5 currently asserts the logging path, not its exclusivity).
- Stale prose references introduced/left by this change in
  `json_stream/comparable.rs`, `json_stream/sink.rs` and `opencode/mod.rs`.
- Criterion 9 currently fails at clippy: `healthy_publications` is unused after
  the selective-failure test was adapted to the v2 health model (build and tests
  pass; `cargo fmt --check` was not reached). This is a required fix regardless of
  this ruling.

## Conductor's hypothesis

The race is an in-scope ordering defect, not a boundary or posture question, and
it has a structural fix consistent with v2: **the checker must not begin
comparing until the initial resync has established a baseline.** Two shapes:

1. Start the checker's loop only after the initial resync completes (the resync
   already runs before the first SSE subscription, so the checker simply follows
   that ordering).
2. Keep the concurrent spawn but classify a sample whose baseline is not yet
   established as `SUPERSEDED`/incomparable — the atomicity rule (behavior 2)
   already provides the class for "the reactive generation moved across my
   observation".

My read: shape 1 is simpler, keeps the instrument's first output trustworthy by
construction, and stays deletable in one piece; shape 2 hides the ordering in a
classification rule and risks a permanently incomparable startup sample. Request
the ruling on the mechanism, and confirm whether the v2 Review Frame still
stands (I believe it does — its expectation that the checker is "zero-write and
race-safe" is what this residual violates, and nothing in it needs rewording).

## Requested

1. Confirm the disposition as an in-scope correct-now defect to be fixed and
   verified by a targeted verification pass (not a new full loop), since the
   loop's stop rule was triggered by a residual whose fix is not contested.
2. Name the mechanism (shape 1, shape 2, or another), including whether the
   checker may ever emit a comparison before a baseline exists.
3. State whether the v2 frame stands unchanged.
