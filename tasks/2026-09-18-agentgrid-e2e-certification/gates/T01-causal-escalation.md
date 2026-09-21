# T01 causal-path escalation

## Finding

The 80/20 contract requires the fixture to keep `/api/event` semantically
silent while the production adapter reaches `GET /api/session/{id}` through its
actual reconcile/list/detail path. That path is not reachable in the current
binary under those conditions.

## Evidence

- With lifecycle SSE frames removed, `make e2e-historical` exits `3` as a
  classified timeout, not the intended semantic red.
- The fixture served `/api/health`, `/api/session?limit=500`, `/api/event`, and
  both permission endpoints.
- It received zero detail requests and zero message requests within the bounded
  deadline; the PTY showed `0 sessions / 0 live`.
- The prior semantic red is invalid for this contract because it used
  `session.execution.succeeded` frames to trigger detail requests.

## Mechanism discovered

The current adapter's reconcile sweep lists sessions and permissions. It does
not issue session detail requests from the sweep. Detail refreshes are produced
by SSE mapping and consumed by the SSE handler. The current fixture sessions are
also treated as running, so the sweep skips message reads.

## Required decision

Re-cut T01 before implementation continues. Candidate directions:

1. Target the actual SSE-triggered detail path, with the independent oracle
   proving that a semantically meaningful lifecycle event does not make an old
   session live merely because the subsequent detail metadata observation is
   received.
2. Change production reconcile behavior first so REST detail is genuinely a
   reconcile path, then certify it in a later test task.
3. Drop the detail-path claim and target the currently reproduced broader
   metadata/reconcile behavior through a different observable stimulus.

Do not reintroduce lifecycle trigger frames under the existing contract and do
not add a production workaround inside T01.
