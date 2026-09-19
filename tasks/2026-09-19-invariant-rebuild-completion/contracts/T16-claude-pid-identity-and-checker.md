# T16 — Claude process identity at ingress + non-mutating PID checker (Milestone 4b, step one)

**Contract version** — 2 (sealed). v1→v2, after T16's pass-1 review and the
advisor's ruling: the deletion-blocking predicate is defined explicitly as
**confirmed original-process death × attention-bearing lease**, which *both*
`PID_DEAD` and `RECYCLED_PID` satisfy; `RECYCLED_PID_WHILE_ATTENTION_BEARING`
becomes its own named blocking finding, and the window's permission condition
requires zero findings of either class. The v1 Review Frame incorrectly grouped
recycled-pid cases with incomparable ones (the advisor's own wording error,
conflicting with the four-class model it approved); it is replaced.

**Review Frame (advisor, v2 — supersedes the v1 frame)** — Context: T16
establishes process identity and evidence for deleting Claude's lease without
changing product behavior; process existence and turn freshness are distinct
facts. Expectations: capture direct hook-parent identity conservatively; bind
routes only to observed tuples; encode capture failure explicitly; use mutually
exclusive probe classes and a defined lease cross-product; treat recycled PID as
confirmed original-process death, while pipeline, identity-change, and TOCTOU
remain incomparable; prove stable sampling, zero writes, route isolation,
meaningful coverage, and complete blocking-cell accounting. Depth: full — identity
provenance, wire validation, process races, classification, and deletion
permission are load-bearing.

**Why this task exists** — Milestone 4b replaces Claude's lease and synthetic
heartbeat with process liveness, under the same two-step deletion as 4a (demote
to a non-mutating checker, observe on Ajeesh's live setup, then delete). T15
(`evidence/T15-claude-liveness-inventory.md`) established the starting facts: the
lease today is **ten** minutes (`MAX_LIFETIME_MILLIS`,
`session_state/machine.rs:312`) with a 30-second synthetic heartbeat; **no process
id crosses the hook boundary at all** (the typed record carries only
`session_id`/`cwd`/`event`/`received_at`, and R14's field table has no pid); and
`kill(pid, 0)` alone is unsound, because a recycled pid makes a dead session look
alive. This task is step one: carry a trustworthy identity from ingress and
instrument the divergence between the lease's verdict and the process probe —
without removing anything.

**Context** — goal: make a Claude route's process identity a fact the adapter can
retain and probe, and produce the observation record that can authorize deleting
the lease · who uses it: the conductor and the reviewer of the deletion step, and
Ajeesh running the window · scale: the Claude adapter's ingress boundary, its
route table, and one new read-only checker lane · criticality: this is the
evidence base for the second half of "zero periodic sweeps, zero synthetic
heartbeats", and its deletion carries the same lost-attention-signal risk as 4a's.

**Boundaries** — owns:

- `crates/dashboard/src/claude/hook.rs` and `wire.rs` — identity capture, the
  bounded envelope fields, decode/validate.
- `crates/dashboard/src/claude/mod.rs` — per-route identity binding, the probe,
  the checker lane and its lifecycle.
- The minimal mapper seam needed to expose route identity to the checker.
- Tests in those modules; `claude.md` R14/R15 (identity fields and bounds) and
  `client.md` R1.7's wording about carrying identity (**not** its removal, which
  is step two).

Required behavior:

1. **Identity captured at ingress, no user-facing config change.** `agentgrid
   claude-hook` is itself the hook command, so it queries its **OS parent**
   (`getppid()` — not a literal `$PPID` environment expansion) and immediately
   samples that pid's Darwin process birth identity (start time). The
   getppid/start-time TOCTOU window is guarded conservatively: if the parent
   cannot be established as the supported direct-Claude shape, the result is an
   explicit unknown, never an ancestor walk and never a guess. Ajeesh changes no
   Claude hook configuration. T03's pipeline caveat stands as an unsupported
   shape, classified incomparable. Command name is corroboration only, never
   identity.
2. **Wire encoding and validation.** The envelope gains the pid and birth
   identity under explicit bounds, validated on decode like every other R14
   field. Two distinct failure semantics, not one: an **intentional capture
   failure** is a bounded, explicit `Unknown(reason)` value; a **malformed or
   out-of-bounds identity is an invalid envelope**, not normalized into unknown —
   otherwise "validated like R14" would be meaningless. If an older compatible
   envelope without the field is to remain accepted, that compatibility is stated
   and maps to unknown; say which and why.
3. **Per-route binding, explicit parent/child policy.** Every delivered hook
   binds its own route — including children keyed `session_id:agent_id` — to the
   exact `(pid, birth identity)` tuple that route's own hook observed. Never
   inherit identity from the logical parent route, and never derive a process
   identity from `agent_id`. Routes carrying the exact same verified tuple may
   form one process-identity group, and a death action may affect only members of
   that exact group; different or unknown tuples stay isolated, so one process's
   death cannot close an unrelated route. A **contradictory tuple for an existing
   route** is `IDENTITY_CHANGED` and incomparable in this step — never a silent
   rebind.
4. **Non-mutating checker, mutually exclusive probe classes.** A read-only lane
   probes each tracked route's identity. The probe outcome is exactly one of:
   - **`PID_ALIVE`** — a process exists at that pid **whose current birth identity
     matches the captured one**.
   - **`PID_DEAD`** — `ESRCH`: no process at that pid.
   - **`RECYCLED_PID`** — a process exists but its current start time differs from
     the captured one. Never alive.
   - **`INCOMPARABLE`** — missing identity, `EPERM`, any other probe error, a
     process that exits between the existence and identity reads (TOCTOU), a
     route whose identity or generation changed during the probe, or an
     `IDENTITY_CHANGED` binding. Never a deletion authorization, never recorded as
     agreement.
   There is **no `AGREE` class**: process existence and lease/turn freshness are
   different facts. The **raw lease category is logged separately** and must not
   be folded into the probe class. The checker must not publish, remove or admit
   a route, finalize `Gone`, advance a heartbeat schedule, or mutate health —
   proven, not asserted.
5. **Cross-product coverage and named safety findings (v2).** Counts are reported
   over the probe-class × raw-lease-category cross-product so the record shows what
   was actually compared, plus explicitly named findings:
   - **`PID_DEAD_WHILE_ATTENTION_BEARING`** — no process at that pid while the
     lease would still present a current, attention-bearing route.
   - **`RECYCLED_PID_WHILE_ATTENTION_BEARING`** — a process exists at that pid
     with a *different* birth identity while the lease would still present a
     current, attention-bearing route. Same hazard, distinct evidence: the record
     must keep "process gone, pid free" and "process gone, pid reused" separately
     named rather than folded together.
   - **`PID_ALIVE_WHILE_EXPIRED_OR_STALE`** — evidence about replacing time expiry,
     **not** proof that a turn is running.
   The blocking predicate is **confirmed original-process death × attention-bearing
   lease**; it is satisfied by either dead class, and both go into
   `safety_findings`. A `RECYCLED_PID` sample whose raw lease category is *not*
   attention-bearing stays recorded in its own cross-product cell and is not
   promoted to a safety finding merely by pid reuse. The contract states, per cell,
   which cells block T17 and which are merely recorded; coverage claims come from
   the cross-product, never from a merged verdict. Lines and summary on **stderr**
   only.
6. **Cadence and lifecycle justified.** The checker's interval and lifecycle are
   stated with reasons in the gate report (what window it must cover, what cost it
   adds), not asserted.
7. **The lease and heartbeat remain untouched and authoritative.** This change
   must not remove, weaken, or bypass the lease or the synthetic heartbeat, and
   must not change any display, publication or health behavior.
8. **Late-envelope ordering recorded, not settled.** A hook can arrive after a
   death decision (T03's kill test left the hook orphaned while reporting a dead
   parent). Step one decides nothing about it, but the requirement — death versus
   late-event ordering, and the single terminal publication — must be recorded in
   the code or the gate report as a **blocking acceptance item for T17**, not a
   deferral.

**must not touch** — the lease, `MAX_LIFETIME_MILLIS`, the heartbeat scheduler or
any publication path; `shell/reclassify`; the JSON classification of `Stale`; the
opencode adapter; `is_running`; anything in `session_state` beyond reading it.

**Conventions** — repo `CLAUDE.md`: logs to stderr, stdout is the
protocol/display channel; the adapter owns all harness-wire interpretation; spec
R-numbers are stable identifiers — cite, never renumber; `make build && make test
&& make clippy && make fmt` clean.

**Skills to read and apply** — `code-quality`, `writing-unit-tests`.

**Acceptance — done when**:

1. **Identity round-trips with the right failure semantics.** A test proves a hook
   event carrying a pid and birth identity delivers both, bounded and validated,
   to the adapter; an intentional capture failure arrives as explicit
   `Unknown(reason)`; and a malformed or out-of-bounds identity is rejected as an
   invalid envelope rather than normalized into unknown (or, if an older
   compatible envelope is deliberately accepted, that mapping is stated and
   tested).
2. **Deterministic probe fixtures, no live processes.** Matching identity →
   `PID_ALIVE`; `ESRCH` → `PID_DEAD`; probe succeeds with a different start time →
   `RECYCLED_PID` and never alive; `EPERM` and any other probe error →
   `INCOMPARABLE`; a process that exits mid-probe → `INCOMPARABLE`, never a
   fabricated `Gone`; an identity change during the probe → `INCOMPARABLE` rather
   than a stale comparison.
3. **Cross-product accounting (v2).** The report shows probe class against raw
   lease category with every cell's blocking status stated, and both
   `PID_DEAD_WHILE_ATTENTION_BEARING` and `RECYCLED_PID_WHILE_ATTENTION_BEARING`
   named as safety findings; a test pins that a recycled pid with an
   attention-bearing lease is a finding while a recycled pid with a
   non-attention-bearing lease is not promoted; and a test pins the distinction
   between "zero safety findings across N comparisons" and "nothing comparable".
4. **No-write proof.** Driving the checker over routes in each class changes
   nothing: registry, routes, publications, `last_updated`/freshness, health, the
   heartbeat scheduler, and every fence/generation.
5. **Stderr discipline** through an injected log seam (the pattern T13 landed), so
   a stray write to stdout fails a test.
6. **Route isolation.** One process's tuple cannot close or alter an unrelated
   route; no child process is invented from `agent_id`; a contradictory tuple is
   reported as incomparable, not rebound.
7. **No behavior change outside the checker**: lease, heartbeat, display,
   publication and health tests are unchanged and passing.
8. **T17 obligations recorded**: late-envelope-after-death ordering and the single
   terminal publication are named as blocking T17 acceptance items, and T17 must
   cite T15's verified ten-minute lease rather than the design documents' stale
   figure.
9. **Specs**: `claude.md` R14/R15 amended for the identity fields, bounds and
   failure semantics; `client.md` R1.7's wording reconciled with carrying identity
   (removal stays step two).
10. `make build && make test && make clippy && make fmt` all clean.

**Gate** — report-only (refine-loop) — safety-net replacement, no review-skipping
(advisor's standing constraint for Invariant 4a and 4b alike).

**Dependencies** — after T15 (gated). T17 (the deletion step) follows only after
Ajeesh's observation window on this checker's record permits it. **Window
permission condition (v2):** the window must show adequate comparable coverage
*and* zero findings of either blocking class —
`PID_DEAD_WHILE_ATTENTION_BEARING` or `RECYCLED_PID_WHILE_ATTENTION_BEARING`. A
window containing a recycled-pid blocking finding cannot authorize T17, however
many other successful comparisons it contains.
