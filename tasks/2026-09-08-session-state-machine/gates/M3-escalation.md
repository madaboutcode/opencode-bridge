# M3 — milestone escalation brief

**Milestone:** M3 — adapters behind the shared machine

**Integrated commits:** T05 `7885caf`; T06 `25027ba`; M2 base `bb76f4b`.

**Calibration:** delivery profile v1; T05 contract/Review Frame v4; T06
contract/Review Frame v3. Both task gates are green and their individual
reports are committed. This is a fit finding at the T07 seam, not a quiet
reopening of either task's internal gate.

**Milestone verdict:** withheld — not yet conformant as a sound basis for T07.

**Findings:**

1. **High — Claude mapper application does not compose with T04
   publication.** The mapper applies through `SessionRegistry` and commits
   private bindings, while T04 publication also applies the event internally.
   No T04 API publishes an already-applied transition or lets Claude commit
   its binding after T04 accepts the event. T07 would have to double-apply,
   bypass heartbeat/publication bookkeeping, or guess binding acceptance.

2. **High — Claude identity/publication binding is not exposed.** T04 emits
   only opaque `SessionKey` targets. Claude's router keeps native-to-key
   mappings private and exposes no key-to-SessionId/parent/project resolution.
   T07 cannot reliably convert ordinary, heartbeat, or Gone projections,
   especially child-routed no-ID attention, into existing `SessionEvent`
   values without duplicating routing state or adding a mapper/publication
   seam. T05 allocates keys internally while T06 uses caller-supplied
   `bind_session`, leaving identity lifecycle asymmetric.

**Fit evidence:** the fresh milestone reviewer reports canonical events contain
no raw wire facts, Claude correlation and OpenCode ordering remain private,
module enrollment and independent ownership fit, and existing deferrals remain
valid. The failure is specifically the application/publication/identity seam
needed by T07.

**Contested views:**

- **Milestone reviewer:** M3 is individually green but blocks correct T07
  wiring; T07 needs an explicit apply/commit/publication seam and Claude
  identity-binding decision.
- **Conductor:** agrees this is a decomposition/interface seam, not an
  implementation defect to patch inside a green mapper gate. The smallest
  correction may be a re-cut M4 contract that authorizes the necessary public
  seam, but reopening T04/T05 ownership or adding a dedicated seam task may
  be required if T07 cannot own it coherently.

**Requested advisor ruling:** decide whether M3 can be signed off with a
re-cut M4/T07 contract, or whether the seam requires a new/reopened task or
milestone. Name the minimum public contracts and ownership boundaries before
M4 execution; do not promote implementation work by assumption.
