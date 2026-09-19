# T12 — Decoupled permission-lane reconciliation

**Contract version** — 1 (sealed)

**Review Frame (advisor, v1)** — Context: last of the sweep's three roles,
extracted into its own independent loop. The one deliberate remaining
periodic REST dependency — justified by the confirmed absence of any
reactive signal for dropped permission frames (T07). Mechanism is
unchanged; only its lifecycle is new. Expectations: (1) session set
sourced from live tracked state (T11's mechanism), not a separate
`list_sessions()` call; (2) cadence chosen and justified in gate report —
not just a number, but a reason; (3) loop lifecycle truly independent of
`run_reconcile_sweep` — no shared timing or state; (4) old sweep's
permission code removed without breaking its remaining not-yet-deleted
roles. Depth: standard — correctness of extraction, not mechanism design.
Full on session-set sourcing (expectation 1) — getting this wrong
reintroduces a hidden `list_sessions()` dependency the resync design
eliminated.

**Context** — goal: extract `run_reconcile_sweep`'s permission-lane
reconciliation (`mod.rs:284-309`, `begin_permission_reconcile_at`/
`apply_permission_reconcile`) into its own independent periodic loop, no
longer riding inside the sweep function T11 is replacing for its other
two roles · who uses it: closes the last of the sweep's three roles
(T07's confirmed finding: permission events have no reactive/gap-detection
mechanism at all — `permission.asked`/`permission.replied` carry no
sequence number, so a dropped frame is invisible even on a fully healthy
connection) · scale: one extracted loop, same underlying REST calls, new
independent lifecycle · criticality: this is Ajeesh's approved narrow
exception to "zero sweeps" — a real, deliberate periodic REST dependency,
justified by this codebase's own bridge component keeping an analogous
backstop for the same class of risk (`decisions.md`'s
2026-09-19 entry). Not eligible for review-skipping under any triage
(advisor's scoping ruling — this is still safety-net-adjacent, and it's
the piece that survives when the rest of the sweep doesn't).

**Delivery profile** — `tasks/2026-09-19-invariant-rebuild-completion/delivery-profile.md`
version 1 · task override: none.

**Boundaries** — owns: extract `mod.rs:284-309`'s permission-reconcile
loop body into its own task (`tokio::spawn`, alongside — not inside —
`run_sse_loop`/T11's resync mechanism, the same way `run_heartbeat_loop`
is already its own independent task per `mod.rs:189-197`). It iterates
the current tracked session set (as maintained by T11's resync + live SSE
admission, not by re-deriving its own session list via `list_sessions()`)
and calls `client.get_permissions(&info.id)` per session, same as today,
on its own timer. Choose and justify the cadence in the gate report —
it does not need to match the old 60s `RECONCILE_INTERVAL`; a narrower or
wider interval is fine if reasoned (this loop's whole job is being the
backstop for a specific narrow risk, not a general staleness sweep).

must not touch: `run_sse_loop`, the resync mechanism (T11's territory);
`is_running`/finished-check logic (T10's territory); `run_reconcile_sweep`
itself is not deleted by this task (T13/T14's territory) — this task only
stops permission reconciliation from depending on that function's
continued existence, so it can be safely deleted later without losing
this capability.

**Conventions** — repo `CLAUDE.md`: adapter-local, core never sees raw
wire format; `CONTRACT` block updated to name this as the one deliberate
remaining periodic REST dependency and why (cite T07/T09's findings and
the bridge precedent, per `decisions.md`); `make build && make test &&
make clippy && make fmt` clean.

**Skills to read and apply** — `code-quality`, `writing-unit-tests`.

**Acceptance — done when**:
1. Permission-lane reconciliation runs as its own independent task, not
   inside `run_reconcile_sweep`.
2. It correctly reconciles permission state for every currently-tracked
   session, sourcing that session set from live tracked state (T11's
   mechanism), not from its own separate `list_sessions()` call.
3. Its chosen cadence is stated and justified in the gate report.
4. `run_reconcile_sweep`'s permission-reconcile code (`mod.rs:284-309`) is
   removed from that function once this task's replacement is verified
   working — leaving `run_reconcile_sweep` with no remaining callers this
   task depended on (only the roles T11 already replaced, staleness and
   admission, remain in the old function, both now dead in favor of T11 —
   confirming the old function is fully ready for T13/T14's retirement,
   without this task deleting it directly).
5. `make build && make test && make clippy && make fmt` all clean.
6. No change to `run_sse_loop`, T11's resync mechanism, or `is_running`.

**Gate** — report-only (refine-loop) — not eligible for review-skipping
under any triage.

**Dependencies** — sequenced after T11 (shared write surface in
`opencode/mod.rs`, per team-lead's write-surface rule — not run in
parallel). Does not depend on T11's specific mechanism working
correctly, only on T11 having landed so both changes don't collide in the
same file.
