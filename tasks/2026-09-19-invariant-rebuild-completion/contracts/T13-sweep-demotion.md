# T13 — Demote the reconcile sweep to a non-mutating divergence checker

**Contract version** — 1 (draft pending the advisor's Review Frame; not
dispatchable until sealed)

**Review Frame** — _(advisor's, pending)_

**Preconditions** — T13 must not begin until T13b and T13c have gated (the
advisor's pre-T13 blocking conditions, `decisions.md` 2026-09-19). T13b closes the
selective-failure liveness gap; T13c makes an unavailable observation display as
unknown instead of a guessed state. Both are landed facts this task compares
against.

**Why this task exists** — Invariant 4a is a **two-step deletion** (PLAN's
Verification posture, advisor ruling): the 60-second reconcile sweep is the last
mutating safety net, and the only environment where the reactive path can be
observed is Ajeesh's live setup. Deleting the sweep outright would remove the
fallback before anything had tested its replacement. Step one — this task —
demotes the sweep into an **instrument**: the same enumeration and message-probe
logic runs on its timer, but it only *compares* what a fresh REST observation
says against the state the reactive path (T11's resync, T12's permission loop,
T13b's retry lane, T13c's unknown-state handling) is maintaining, and logs
divergence to stderr. Ajeesh then runs that checker on his live setup for a
window he chooses; zero under-reporting divergence permits T14 to delete the
sweep.

**Context** — goal: convert the sweep from a state-mutating reconciler into a
non-mutating divergence detector whose output can falsify the reactive path ·
who uses it: Ajeesh, running it against his own opencode2 server and reading its
stderr log · scale: same enumeration/request shape the sweep has today, minus
every write · criticality: it is the instrument the release bar's liveness claim
is observed through, and its classification rules decide whether the observation
window means anything.

**Boundaries** — owns:

- `crates/dashboard/src/opencode/mod.rs`: `run_reconcile_sweep` and whatever
  replaces it as the checker loop, plus the module `CONTRACT` text that
  describes it.
- The divergence classification and its stderr line format.
- `docs/specs/dashboard/client.md` R4 / R1.7 — the requirements that currently
  describe the sweep as a state-mutating reconcile must describe the checker and
  its temporary role instead (T14 removes the remaining periodic-sweep wording
  when it deletes the checker; Milestone 6 is the final audit).

Required behavior:

1. **Non-mutating by construction.** The checker must not mutate session state,
   publish snapshots or events, admit or fence routes, or advance any generation
   used by the reactive path. It reads, observes, compares, logs.
2. **Divergence classes, distinct and labelled:**
   - **`UNDER-REPORT`** — the maintained state says `Idle`/absent while a
     *successful* REST observation says the session is running. This is the
     deletion-blocking class (PLAN's rollback trigger 1).
   - **`OVER-REPORT`** — the maintained state says running while a successful
     REST observation says the turn finished. A finding to investigate, not a
     blocker (PLAN's rollback trigger 1, second half).
   - **incomparable** — the observation was unavailable, so no divergence
     judgement is possible. An unavailable observation must be classified
     incomparable and **never** as divergence in either direction (advisor's
     ruling; this is the failure mode T13a found, and it must not reappear inside
     the instrument).
3. **Line content.** Each divergence line names the native session id, both
   states, and the basis of the REST observation, on **stderr** only (repo rule:
   logs to stderr, stdout is the protocol/display channel).
4. **Coverage.** The checker keeps running for the whole window with no
   operator kill switch other than process exit, and it observes every session
   the reactive path currently tracks plus any it does not (an unreported session
   is exactly what `UNDER-REPORT` exists to catch).
5. **Retire mutation protection only where it was the sweep's.** Any fence or
   generation that exists solely to protect the sweep's own writes may be removed
   once the checker no longer writes — **by named owner**, in the code's retained
   fencing note. Anything with another owner stays (standing rule from the T11
   escalation disposition).
6. **Deletable in one piece.** T14 must be able to remove the checker plus any
   generation/fence used solely by it, without disturbing the independently owned
   detail-supersession guarantee.

**must not touch** — the reactive path: `run_sse_loop`, `run_reconnect_resync`
and its retry lane, the permission reconcile loop or its ordering seam,
`is_running`, the epoch handling (T11/T12/T13b/T13c's); the checker's own
deletion (T14's).

**Conventions** — repo `CLAUDE.md`: adapter-local reasoning stays adapter-local;
`CONTRACT` blocks stay in sync with the behavior they describe; spec R-numbers
are stable identifiers — cite, never renumber; `make build && make test &&
make clippy && make fmt` clean.

**Skills to read and apply** — `code-quality`, `writing-unit-tests`.

**Acceptance — done when**:

1. A test proves the checker mutates nothing: with maintained state diverging
   from REST observations in both directions, the session registry, published
   snapshots and generations are unchanged, and the divergences are logged.
2. `UNDER-REPORT` and `OVER-REPORT` are produced as distinct classes, and an
   unavailable observation produces the incomparable classification — never a
   divergence line, and never a running inference.
3. A test drives the `UNDER-REPORT` case end to end: maintained `Idle` (or
   absent) plus a successful REST observation of a running turn yields one
   `UNDER-REPORT` line naming the native session id and both states.
4. The line format goes to stderr, and a test pins that nothing is written to
   stdout by the checker.
5. `client.md` R4/R1.7 no longer describe the sweep as a state-mutating
   reconcile; they describe the checker and its temporary role.
6. No fence or generation is removed unless it existed solely for the sweep's
   writes, with the remaining owners named in the code.
7. No change to the reactive path or `is_running`.
8. `make build && make test && make clippy && make fmt` all clean.

**Observation window (Ajeesh's action, not part of this task)** — after this
gates, Ajeesh runs the checker against his live setup for a window he chooses.
Zero `UNDER-REPORT` divergence permits T14; any single instance blocks deletion
and reopens the milestone (PLAN's rollback triggers, binding). The advisor's
standing caveat: a quiet window with no SSE disconnects gives T11's reconnect
path **no** empirical coverage, so the window's result must not be reported as
verifying it — only the checker's own tests cover that path.

**Gate** — report-only (refine-loop) — safety-net removal always gets a reviewer
(advisor's hard constraint); not eligible for review-skipping under any triage.

**Dependencies** — after T13b and T13c (both gated), before T14. T14 deletes the
sweep only after the observation window shows zero under-reporting divergence.
