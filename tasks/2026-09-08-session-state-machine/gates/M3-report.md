# M3 — adapters behind the shared machine

**Milestone:** M3  
**Run branch:** `feature/session-state-machine`  
**Verdict:** signed off  
**Advisor:** `sol`, 2026-09-09

## Gated tasks

- T05 Claude ingress mapper — `7885caf`, individually green and closed.
- T06 OpenCode ingress/reconciliation mapper — `25027ba`, individually green
  and closed.
- T07 corrective adapter-runtime handoff — `d4fda6a`, individually green and
  closed.

## Fit outcome

The fresh milestone-fit review found no above-line findings. The decomposition
holds: Claude wire mapping/correlation remains private to T05, OpenCode
decoding/fencing/quarantine remains private to T06, and T07 owns the shared
exactly-once apply/publication and identity lifecycle seam. T07's typed
receipts, caller-supplied keys, bidirectional identity bindings, heartbeat
resolution, identified Gone delivery, and retry ordering compose without
reopening reducer or mapper-private semantics.

The initial `gates/M3-escalation.md` is superseded by the corrective T07 gate;
it remains historical evidence of why the seam was recut, not an open task or
milestone escalation.

## Retained deferrals

The approved delivery-profile deferrals remain unchanged:

1. Question-tool failure/cancellation.
2. Uncorrelated Claude permission resolution.
3. Concurrent human-wait UI/representation.
4. Claude parallel-tool ordering evidence.
5. Admission exhaustion and eviction policy.

No deferral was promoted at this milestone.

## T08 entry conditions

T08 is now authorized for decomposition. Its sealed contract must require:

- Claude uses `map_and_publish` and OpenCode uses `publish_output` as the only
  authoritative handoffs.
- Runtime-owned admission binds fresh keys and core identity before dispatch;
  no separate event application, generic-output materialization, or diagnostic
  inference occurs.
- OpenCode admission/re-admission is serialized with pending publication;
  pending output cannot be overtaken after sink failure.
- Heartbeats flow through the same identity handoff.
- Superseded adapter reducers are removed only after replacement wiring and
  integrated regression evidence are covered by the T08 contract.
