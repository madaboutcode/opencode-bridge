# T07 — Does SSE's permission lane subsume REST permission reconciliation?

## Verdict

**Not subsumed.** The sweep's permission-lane reconciliation (`GET
/session/{id}/permission`, `crates/opencode-client/src/opencode.rs:658-661`)
has a genuine independent role that Milestone 4a's reconnect handshake, as
currently designed (`GET /api/session/active` on SSE
keepalive/disconnect — `tasks/2026-09-19-invariant-rebuild-completion/PLAN.md:27-29`),
does not cover. The gap is structural, not incidental: `permission.asked`/
`permission.replied` are the one opencode event family with no gap-detection
mechanism at all, so no reactive trigger exists that could ever call REST
reconciliation on their behalf.

## Why the two are structurally different populations

`mapper.rs:1207-1213` carves `permission.asked`/`permission.replied` out of
the `durable.seq` gate before it is even checked:

```
// Ephemeral, id-correlated admission lane (design §7's Candidate 2):
// a named allowlist of exactly these two kinds, checked here before
// the durable-sequence gate below — never a blanket "no seq -> try
// anyway" bypass. Every other kind still requires `durable.seq`.
if matches!(kind, "permission.asked" | "permission.replied") {
    return self.map_permission_fragment(native_id, event, observed_at);
}
```

`mapper_permission.rs:1-13` confirms why: this is opencode's
"ephemeral/id-correlated" event family, which "carry no `durable` envelope
at all" — no sequence number, no ordering guarantee, dedup by domain id only.

Consequence: for the durable/sequenced event family, a dropped or
out-of-order frame is *detectable* — `durable.seq` has a hole, the route is
quarantined, and `fetch_and_commit_detail` runs a targeted REST refresh
(`mod.rs:500-504`, `output.detail_refreshes`). That is a genuine
gap-triggered backstop: SSE itself notices something is wrong and reactively
calls REST to fix it. The reconnect handshake generalizes the same pattern
at the connection level (SSE keepalive timeout → reconnect → re-query).

Permission events have no equivalent detection path. If opencode drops a
`permission.asked` or `permission.replied` frame — for any reason, including
one that never breaks the SSE connection or trips a keepalive timeout — the
dashboard has no signal that anything was missed. There is no sequence
number to show a hole, and (per `mapper_permission.rs` CONTRACT, lines
17-32) the lane's own semantics don't try to infer loss from event content
either: a `replied` for an untracked id is defined as a silent `NoOp` (line
29-32, opencode's own sibling-gate auto-resolution shape), not a signal that
something was missed.

## The reconnect handshake, as designed, doesn't reach permission state either

`PLAN.md:27-29` and `PLAN.md:104-109` describe Milestone 4a Part B's
reconnect handshake as `GET /api/session/active`, confirmed live to return
`200 {"data":{}}` when idle. This is a session-liveness/admission endpoint —
it answers "which sessions currently exist," the same question `T06` is
evaluating for admission subsumption. It is a different endpoint from the
one permission reconciliation calls: `GET /session/{id}/permission`
(`opencode.rs:643-661`, "opencode's authoritative list of a session's
currently pending permission requests"). Nothing in the handshake's response
shape carries permission data, so even a session correctly re-admitted by
the handshake would carry no reconciled permission state from that call
alone.

The sweep's existing permission-reconcile loop (`mod.rs:284-309`) is a
second, separate loop over the same session list, run after admission
(`mod.rs:284-286` comment: "Applied after the sweep's own
observation/re-admission handling above"). It re-fetches permission state
for **every** tracked session on **every** pass — not only ones that were
just (re)admitted or just came out of quarantine. `mapper_permission.rs:151-163`'s
`reconcile_wanted` doc confirms this is intentional: both `run_reconcile_sweep`
and `fetch_and_commit_detail` fetch the permission list "unconditionally on
every invocation," which the code calls out as already stronger than a
"should I refetch" gate would give it.

## Concrete scenario a test/human could observe

1. Dashboard is attached to a session via SSE; the connection is healthy and
   never drops, so no keepalive timeout ever fires and the Milestone 4a
   reconnect handshake never runs for this session.
2. opencode emits `permission.asked` for a new gate, but the frame is lost in
   transit (dropped by a proxy, coalesced, or any other transport hiccup that
   doesn't kill the SSE stream itself).
3. Because this event family carries no `durable.seq`, nothing detects the
   loss. `map_sse_fragment` never quarantines the route (that mechanism only
   watches the durable lane), so `fetch_and_commit_detail`'s event-driven
   detail refresh is never triggered for this reason either.
4. The dashboard shows no pending permission for a session that opencode
   actually has blocked on human approval — a `NeedsYou` state never
   surfaces — until the periodic sweep's permission-lane loop
   (`mod.rs:284-309`) next runs and calls `GET /session/{id}/permission`,
   which returns the pending gate and corrects the badge via
   `apply_permission_reconcile`'s `Applied { decision: Opened(_), .. }` path
   (`mapper_permission.rs:266-274`).

Removing the periodic sweep in favor of only the reconnect handshake (which
never fires in this scenario, since the connection never dropped) would
leave this permanently unrecovered rather than eventually self-correcting.

## Does the reconnect handshake's session-state re-query "imply" permission
## safety? No.

The handshake closes the analogous gap for session *admission/liveness*
(same shape as Milestone 3's SSE-plus-reconnect pattern for session state).
It does not extend to permission state because (a) it calls a different,
narrower endpoint that doesn't carry permission data, and (b) its trigger
condition (SSE connection state change) is not the same event as "a
permission event was lost," which — per the structural argument above — can
happen with the connection fully intact.

## Answer to the scoping question

If Milestone 4a wants to fully close this gap reactively (matching the
Milestone 3 pattern), it needs its own reactive trigger for permission state,
not a byproduct of the session reconnect handshake. The candidates visible in
the current code:
- Keep an unconditional, periodic permission-lane poll (what
  `run_reconcile_sweep` does today) — contradicts Invariant 4's "zero
  sweeps" framing but is the only mechanism that can catch a
  silently-dropped permission frame that doesn't correlate with any
  connection-level event.
- Accept the gap as out of scope/self-healing only when some other trigger
  (a later `permission.replied`, a later durable event on the same session
  triggering `fetch_and_commit_detail`, or the session's own natural
  detail-refresh events) happens to also refresh permission state — this is
  weaker than today's guarantee and needs an explicit scoping decision, not
  an assumption that the handshake already covers it.

This is a scope decision for Ajeesh/the run, not one this investigation
resolves.

## Note: contract's citation of design-candidates.md "Gap 3" does not match

The T07 contract (line 20-22) says "Gap 3" in
`tasks/2026-09-14-invariant-rebuild/design-candidates.md` is "already
annotated during this run's Reconciliation as superseded-by-Invariant-4" and
should be read "for the original reasoning" behind the permission-reconcile
path. Checked directly: `design-candidates.md` never mentions "permission"
anywhere (`grep -i permission` returns no hits). Its "Gap 3" section
(lines 68-85) is about Claude's periodic PID-liveness probing — unrelated to
OpenCode permission reconciliation. The 2026-09-19 "Superseded note" (lines
59-66, about "already available via the 60s sweep" reasoning being
superseded by Invariant 4's reactive design) is attached to **Gap 2**
(epoch/containment discussion), not Gap 3, and Gap 2 also never mentions
permissions specifically — it's about the epoch/containment sweep argument
in general. Neither section documents "the original reasoning" for the
permission-reconcile code path specifically; that reasoning lives in
`tasks/2026-09-10-turn-boundary-fence-race-implementation.plan.md` §6/§7 and
`tasks/2026-09-09-opencode-permission-detection.design.md` §7, which are the
documents actually cited by the code's own comments
(`mapper.rs:292-293,584-586,1596`, `mapper_permission.rs:5-13`). This
investigation used those instead, since they are what the code itself points
to. Flagging this citation mismatch rather than silently substituting
sources, per T07's own citation discipline.
