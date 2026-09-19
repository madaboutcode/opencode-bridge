# T13 — Demote the reconcile sweep to a non-mutating divergence checker (with cold-start restoration)

**Contract version** — 2 (sealed). v1→v2, after T13's pass-1 review and the
advisor's escalation adjudication: the demoted sweep's immediate first pass owned
**cold-start enumeration and admission**, so a behavior-preserving demotion must
restore that role. The owns list gains `run_sse_loop`'s initial-connect branch
(reusing T11/T13b's resync — never a second cold-start implementation), and the
health states that only the sweep's write could reach are removed with their
plumbing rather than left unreachable.

**Review Frame (advisor, v2 — supersedes the v1 frame)** — Context: T13 demotes
the last mutating sweep while restoring cold-start population that its first pass
implicitly owned; deletion is safe only if admission survives and the checker is
trustworthy. Expectations: reuse one serialized resync before initial and
replacement SSE subscriptions; prove silent pre-existing sessions are admitted;
keep the checker zero-write and race-safe with explicit coverage; derive
Reconnecting from transport fact alone and remove sweep-only health; preserve
named non-sweep fences and selective-failure semantics. Depth: full — review
lifecycle control flow, cold-start failures, health transitions, observation
atomicity, and deletion readiness end to end.

**Preconditions** — met: T13b (cf09ae2) closes the selective-failure liveness gap
and T13c (04b0e6e) makes an unavailable observation display as an explicit
unknown, with producers distinguishing known-running from unavailable. Those are
the landed facts this task measures and builds on.

**Why this task exists** — Invariant 4a is a **two-step deletion** (PLAN's
Verification posture, advisor ruling): the 60-second reconcile sweep is the last
mutating safety net, and the only environment where the reactive path can be
observed is Ajeesh's live setup. Deleting it outright would remove the fallback
before anything tested its replacement. Step one — this task — demotes the sweep
into an **instrument**: the same enumeration and message-probe logic runs on its
timer, but it only *compares* what a fresh REST observation says against the
state the reactive path (T11's resync, T12's permission loop, T13b's retry lane,
T13c's unknown handling) maintains, and logs the classification to stderr.
Ajeesh then runs it on his live setup for a window he chooses; the resulting
coverage record is what may authorize T14.

**Context** — goal: convert the sweep from a state-mutating reconciler into a
non-mutating detector whose output can falsify the reactive path, *while
preserving everything the sweep's write actually provided to the product* — of
which cold-start population is the load-bearing piece (its immediate first pass
was the adapter's only startup enumeration/admission path) · who uses it: Ajeesh,
against his own opencode2 server, reading its stderr log · scale: same
enumeration/request shape as today's sweep, minus every write, plus one resync
before the first SSE subscription · criticality: it is the instrument the release
bar's liveness claim is observed through, and its atomicity plus its
classification rules decide whether the observation window means anything.

**Boundaries** — owns:

- `crates/dashboard/src/opencode/mod.rs`: `run_reconcile_sweep` and whatever
  replaces it as the checker loop, the comparison/classification logic, the
  coverage summary, the module `CONTRACT` text describing them, and —
  **v2** — `run_sse_loop`'s **initial-connect branch only**, so the first
  subscription is preceded by the same resync the reconnect path runs. Invoke
  the existing mechanism; do not write a second cold-start implementation, and do
  not otherwise change the reactive path.
- The health derivation and its plumbing: `OpencodeState::SseReconnecting`
  derived from the reconnect flag alone, `SweepOnly` and sweep-freshness plumbing
  removed (see behavior 10).
- `docs/specs/dashboard/client.md` R4 / R1.7 — the requirements that currently
  describe the sweep as a state-mutating reconcile must describe the checker and
  its temporary role instead, and the health requirements must match the reduced
  state set (T14 removes the remaining wording when it deletes the checker;
  Milestone 6 is the final audit).

Required behavior:

1. **Non-mutating by construction.** The checker must not mutate or advance
   anything the reactive path owns or reads: session registry state, published
   snapshots, sessions' observation/unknown markers, **adapter and global health
   state**, **route/admission state**, **permission-lane state**, and **every
   fence and generation** (including any used by the sweep today). It reads,
   observes, compares, logs. A pre/post check that nothing it touched changed is
   part of the acceptance, not an implementation detail.
2. **Stable comparison window (atomicity).** A fresh REST result and the
   maintained state are not an atomic pair. The checker must read an existing
   reactive generation/watermark **before and after** its REST observation; if it
   changed, the sample is classified `SUPERSEDED` and **no directional
   divergence is emitted**. The checker may read that owner and never advance it.
3. **Classification, five distinct classes:**
   - **`UNDER-REPORT`** — maintained state says `Idle`/absent, a *successful* REST
     observation says running. The deletion-blocking class (PLAN rollback
     trigger 1).
   - **`OVER-REPORT`** — maintained state says running, a successful REST
     observation says the turn finished. A finding to investigate, not a blocker.
   - **`INCOMPARABLE`** — the observation was unavailable. Logged with the
     session id and the failure basis; **never** counted as divergence in either
     direction. This is the failure mode T13a found and it must not reappear
     inside the instrument.
   - **`SUPERSEDED`** — the sample's reactive generation changed across the
     observation (behavior 2). Logged; non-directional.
   - **`UNRESOLVED`** — the maintained state is Unknown (T13c's marker) while the
     REST observation *succeeded*. Neither `UNDER` nor `OVER`, and always logged.
     A transient sample within T13b's retry cadence is diagnostic; **persistence
     beyond the isolated retry lane's maximum retry interval blocks T14**, because
     it proves observation is available while the reactive path is not converging.
4. **Line content.** Each classification line names the native session id, the
   class, both sides where they exist, and the basis of the REST observation, on
   **stderr** only (repo rule: logs to stderr; stdout is the protocol/display
   channel).
5. **Coverage accounting.** The checker records enough summary evidence to
   distinguish *"zero under-reports across N successful comparisons"* from
   *"nothing was comparable"*: at minimum, counts of successful comparisons,
   `INCOMPARABLE`, `SUPERSEDED`, `UNRESOLVED`, `UNDER-REPORT` and `OVER-REPORT`,
   reported so Ajeesh can read them at the end of a window and mid-window.
6. **Coverage cannot be silent.** An unavailable observation is logged as
   `INCOMPARABLE` (not dropped), and a sample that cannot be judged is never
   reported as agreement.
7. **Retire mutation protection only where it was the sweep's.** Any fence or
   generation that exists solely to protect the sweep's own writes may be removed
   once the checker no longer writes — **by named owner**, in the code's retained
   fencing note. Anything with another owner stays (standing rule from the T11
   escalation disposition).
8. **Deletable in one piece.** T14 must be able to remove the checker plus any
   generation/fence used solely by it, without disturbing the independently owned
   detail-supersession guarantee.
9. **Cold-start population restored (v2).** On initial connection,
   `run_sse_loop` must run the **same** resync the reconnect path runs (T11's
   mechanism with T13b's failure policy) *before* opening the first SSE
   subscription — one serialized resync, not a second cold-start implementation.
   A session that already exists at startup — for example one waiting on a
   permission prompt raised before `agentgrid` launched — is enumerated, admitted
   and rendered **without needing any post-start SSE event**. Failure policy is
   identical to the reconnect path: a global `list_sessions()` failure retries the
   whole resync with backoff and opens no subscription; a selective per-session
   failure never withholds the subscription.
10. **Health derives from transport fact (v2).** `SseReconnecting` is derived from
    the reconnect lifecycle flag alone — direct transport fact, which stays honest
    now that the sweep refreshes nothing. `SweepOnly` and the sweep-freshness
    plumbing (`last_sweep_ok`, `note_sweep_ok`) are **removed** with their dead
    branches and the tests that manufacture sweep health directly; `Unavailable`
    remains appropriate only when the adapter is neither connected nor actively
    reconnecting. Health specs are updated in this change — a clean cutover, not
    deferred cleanup.

**must not touch** — the reactive path **beyond invoking the existing resync from
the initial-connect branch**: `run_reconnect_resync`'s internals, its retry lane,
the permission reconcile loop or its ordering seam, `is_running`, the epoch
handling, T13c's unknown-marker semantics (T11/T12/T13b/T13c's); the checker's
own deletion (T14's).

**Conventions** — repo `CLAUDE.md`: adapter-local reasoning stays adapter-local;
`CONTRACT` blocks stay in sync with the behavior they describe; spec R-numbers
are stable identifiers — cite, never renumber; `make build && make test &&
make clippy && make fmt` clean.

**Skills to read and apply** — `code-quality`, `writing-unit-tests`.

**Acceptance — done when**:

1. **No-write proof.** A test drives the checker against maintained state that
   diverges from REST observations in both directions and asserts that nothing
   changed: session registry, published snapshots, observation/unknown markers,
   adapter and global health, route/admission state, permission-lane state, and
   every fence/generation — with the divergences logged.
2. **Atomicity race test.** A test where a live SSE event or resync updates a
   session during the checker's REST observation yields `SUPERSEDED` and **no**
   `UNDER-REPORT`/`OVER-REPORT` line — the checker cannot manufacture a
   divergence out of a race.
3. **Classification tests.** `UNDER-REPORT` end to end; `OVER-REPORT` distinctly;
   an unavailable observation yields `INCOMPARABLE` and never a directional line;
   REST-running plus maintained `Unknown` and REST-finished plus maintained
   `Unknown` both yield `UNRESOLVED`.
4. **Coverage accounting.** The summary distinguishes "zero under-reports across
   successful comparisons" from "nothing comparable", with the counts of behavior
   5 present, and a test pins that distinction.
5. **Stderr discipline.** The lines and the summary go to stderr; a test pins
   that the checker writes nothing to stdout.
6. **Cold start (v2).** Driving the real loop: a session already waiting before
   `agentgrid` starts is enumerated, admitted and rendered **without** emitting a
   post-start SSE event; the resync completes before the first SSE subscription
   opens; a cold-start *selective* per-session failure does not withhold that
   subscription, while a cold-start *global* list failure retries without
   subscribing.
7. **Health (v2).** `SseReconnecting` is reachable from the reconnect flag alone
   with the sweep-freshness plumbing gone; `SweepOnly`, `last_sweep_ok` and
   `note_sweep_ok` no longer exist, their tests are replaced rather than left
   manufacturing the removed state, and the health specs state the reduced set.
8. `client.md` R4/R1.7 no longer describe the sweep as a state-mutating
   reconcile; they describe the checker and its temporary role.
9. No fence or generation is removed unless it existed solely for the sweep's
   writes, with remaining owners named in the code; no change to the reactive
   path beyond the initial-connect resync of behavior 9.
10. `make build && make test && make clippy && make fmt` all clean.

**Observation window (Ajeesh's action, not part of this task)** — after this
gates, Ajeesh runs the checker against his live setup for a window he chooses.
Deletion is permitted only by a coverage record showing **zero `UNDER-REPORT`
divergence, at least some successful comparisons, and no `UNRESOLVED` persisting
beyond T13b's maximum retry interval**; any single `UNDER-REPORT` instance blocks
deletion and reopens the milestone (PLAN's rollback triggers, binding). The
advisor's standing caveat: a quiet window with no SSE disconnects gives T11's
reconnect path **no** empirical coverage, so the window's result must not be
reported as verifying it — only the checker's own tests cover that path. Cold
start, by contrast, is now exercised on every launch, including the window's own.

**Gate** — report-only (refine-loop) — safety-net removal always gets a reviewer
(advisor's hard constraint); not eligible for review-skipping under any triage.

**Dependencies** — after T13b and T13c (both gated), before T14. T14 deletes the
sweep only after the observation window's coverage record permits it.
