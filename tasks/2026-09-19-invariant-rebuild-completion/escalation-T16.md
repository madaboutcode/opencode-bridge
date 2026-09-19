# T16 escalation — which cross-product cells block T17 (contract gap)

**Status:** open, 2026-09-19. Raised by `reviewer-t16b`'s pass-1 review of T16
(contract v1). The implementer is still in its loop; the affected change is held.

## Calibration

Delivery profile v1 (with its approved amendment) · contract T16 v1 · Review Frame
v1. Passes: 1.

## The gap

Behavior 5 requires coverage over the probe-class × raw-lease-category
cross-product and names **`PID_DEAD_WHILE_ATTENTION_BEARING`** as the safety
finding that blocks the deletion step (T17). The implementation marks exactly that
one cell `BLOCKS_T17` and excludes every other cell from `safety_findings` —
faithfully matching the contract as written.

But `RECYCLED_PID` proves the captured process is dead: the pid now belongs to an
unrelated process. So **`RECYCLED_PID` × attention-bearing lease is the same
hazard** as `PID_DEAD` × attention-bearing lease — a route the product would
present as needing attention whose owning process no longer exists — yet it is
classified `RECORDED_ONLY`.

## Consequence

Ajeesh's observation window is read against a permission condition that ignores a
class equivalent to the one that blocks deletion. If a recycled-pid case occurs
during the window (a dead Claude whose pid is reused), the record would not flag
it, and T17 could be authorized on evidence that contains a blocking safety case.
The window is the only environment where this can be observed, so the permission
condition has to be right before it is interpreted.

## Conductor's hypothesis

The blocking condition should be defined as **process-deadness × attention-bearing
lease**, where process-deadness is satisfied by `PID_DEAD` *or* `RECYCLED_PID`.
`RECYCLED_PID` is strictly stronger evidence than `PID_DEAD`: it proves both that
the original process is gone and that the pid is now someone else's. The contract
named only the `PID_DEAD` cell because the four probe classes were enumerated
before this cross-product existed, not because the recycled case was judged
benign.

## Requested

1. Confirm or correct the blocking-cell definition, and say whether
   `RECYCLED_PID` × attention-bearing must also appear in `safety_findings` (my
   read: yes, and it should be its own named finding rather than folded into the
   `PID_DEAD` one, so the window record distinguishes "process gone, pid free"
   from "process gone, pid reused").
2. Say whether the "zero findings across N comparisons versus nothing comparable"
   permission wording needs the same sharpening — specifically whether a window
   with successful comparisons but a `RECYCLED_PID`-class finding may ever
   authorize T17.
3. State whether the cell-definition change needs a contract v2 bump and a
   re-issued Review Frame (and if so, provide the frame text), or whether it is a
   clarification that leaves the v1 frame in force.

## Context the ruling can rely on

The rest of T16's pass-1 review found the core semantics sound: capture via the OS
parent query plus a birth-time sample with a conservative TOCTOU guard; per-route
tuple binding with no inheritance and no `agent_id` derivation; four mutually
exclusive probe classes with no `AGREE`; identity round-trip with `Unknown(reason)`
distinct from invalid-envelope rejection; the injected stderr seam; and no
mutation path found in the checker. The open findings are ordinary
implementation/completeness items (T17 obligations unrecorded, cadence
unjustified, the real errno/`ps` mapping untested, a tautological no-write test, a
likely clippy failure) and are being fixed in parallel.
