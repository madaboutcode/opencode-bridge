# M3 — adapters behind the shared machine

**Run branch:** `feature/session-state-machine`  
**Task commits:** T05 `7885caf`, T06 `25027ba`, T07 `d4fda6a`  
**Reviewer:** fresh `luna-high` milestone-fit reviewer  
**Verdict:** sign-off-ready

## Fit evidence

- **Decomposition holds.** T05 owns Claude wire mapping/correlation; T06 owns
  OpenCode decoding, ordering fences, and quarantine; T07 owns only the
  adapter/runtime handoff. No shared reducer or mapper-private semantics were
  reopened.
- **Exactly-once seam is sound.** T07's authoritative publication path applies
  each canonical event once, enqueues the resulting projection, commits
  publication bookkeeping afterward, and returns a typed receipt. Failed
  publication retains retry state without reapplying the event.
- **Claude receipts are safe.** T05 stages native bindings and commits them
  only from a successful retained-`ToolStarted` receipt. Rejected starts, sink
  failures, overlapping waits, terminal cleanup, and child/no-ID routing are
  covered.
- **Identity lifecycle composes.** Both mappers maintain native-route → key and
  key → identity bindings. Caller-supplied keys, retired-key rejection, and
  OpenCode fresh-key re-admission are represented and tested.
- **Heartbeat and Gone paths compose.** Heartbeats reuse cached projections
  through the same identity binding. Gone materializes an identified
  `SessionEvent::Gone`, enqueues before registry/identity cleanup, and preserves
  retry state after sink failure.
- **T05/T06 internals remain appropriately private.** Canonical events contain
  no raw wire facts; OpenCode transport ordering and Claude correlation do not
  leak into shared state.

## Findings

None. No above-line M3 fit findings remain. T05 `7885caf`, T06 `25027ba`, and
T07 `d4fda6a` form a coherent migration foundation under the approved delivery
profile and sealed contracts.

## Retained deferrals

Unchanged approved deferrals:

1. Question-tool failure/cancellation.
2. Uncorrelated Claude permission resolution.
3. Concurrent human-wait UI/representation.
4. Claude parallel-tool ordering evidence.
5. Admission exhaustion and eviction policy.

## T08 boundary implications

- T08 must use the authoritative mapper handoffs: Claude
  `map_and_publish` and OpenCode `publish_output`. It must not separately apply
  events, materialize generic publication outputs, or infer acceptance from
  diagnostics.
- Admission remains runtime-owned: allocate/admit the key, bind the native
  route and core identity, then dispatch events.
- OpenCode `AdmissionRequired` and re-admission decisions must be serialized
  with publication. A prior Gone must successfully publish before its old
  identity/key is retired; re-admission must use a fresh key and identity
  lifecycle.
- Sink failure must stop the runtime and preserve the same envelope/mapper
  output for retry; later events must not overtake pending output.
- Heartbeats must flow through the mapper identity handoff, and T08 must remove
  the superseded adapter reducers only as part of its sealed migration contract.
