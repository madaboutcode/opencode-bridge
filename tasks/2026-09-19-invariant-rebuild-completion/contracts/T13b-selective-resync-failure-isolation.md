# T13b — Selective reconnect-resync failure isolation

**Contract version** — 1 (draft pending the advisor's Review Frame and scope
ruling on the failed-fetch false-Running finding; not dispatchable until sealed)

**Review Frame** — _(advisor's, pending)_

**Why this task exists** — T13a (`evidence/T13a-reconnect-failure-adjudication.md`)
found that a persistent per-session message-history failure is **undetermined by
documentation** — nothing in this repo permits or excludes it — and that the
landed reconnect resync converts any single session's fetch error into
`ReconnectResync::Retry`, which discards the other sessions' already-fetched
results, commits nothing, and withholds the one global SSE subscription for
**every** session, unboundedly (500 ms → 30 s backoff; 30 s per-request timeout;
`crates/dashboard/src/opencode/mod.rs:443-469`, `527-605`). The advisor's
T11-escalation disposition (`decisions.md`, 2026-09-19) forbids carrying that
behavior across T13's demotion of the only mutating fallback. T13 stays blocked
until this lands.

**Context** — goal: make one session's message-fetch failure unable to suppress
any other session's live attention signals, without weakening the resync's
authoritative-replacement guarantee for the sessions it *can* establish · who
uses it: the reconnect path (T11's mechanism), used by every tracked session ·
scale: reconnect-time only, per listed session · criticality: the release bar's
"No lost attention signal" — this is the difference between one degraded session
and every session going dark after the sweep is demoted.

**Boundaries** — owns:

- `crates/dashboard/src/opencode/mod.rs`: `run_reconnect_resync`,
  `resync_message_fetch`, the map/commit path and runtime lock ordering
  (`443-469`, `527-605`), and the reconnect loop's retry classification.
- `crates/dashboard/src/opencode/mod_tests.rs`: the reconnect control-flow tests,
  including the existing test at `854-890` which asserts whole-resync retry for
  an undifferentiated REST failure — that test encodes the policy this task
  narrows, so it must be updated, not left contradicting the new behavior.
- `docs/specs/dashboard/client.md` R4 (around lines 429-436) — spec sync in the
  same change, per the delivery profile.

Required behavior:

1. A **per-session** message-fetch failure (either the newest-message probe or
   the subsequent full-history request) must not withhold the replacement SSE
   subscription: the other listed sessions' fetched results are committed as
   usual, the failing session retains its prior committed snapshot unchanged,
   and the global subscription opens without waiting for the failed endpoint to
   recover.
2. A **newly listed** session whose current turn state cannot be established must
   not be admitted on that attempt (no fabricating a state for a session whose
   fetch failed).
3. A **global** `list_sessions()` failure keeps today's behavior: whole-resync
   retry with backoff, `Retry`, no subscription.
4. No per-session retry storm: state how a persistently failing session is
   retried (it is re-attempted on the next reconnect attempt / whatever policy
   you choose) and justify the choice in the gate report.
5. The `run_reconnect_resync` doc comment and `client.md` R4 must describe the
   partial, conservative failure behavior, replacing the current "one full
   resync … and only then re-subscribes to SSE" and "A failed list or message
   request leaves existing state untouched and returns `Retry`; the SSE loop
   backs off and retries the complete resync without opening a new
   subscription" text.

**must not touch** — permission-lane reconciliation and the permission
reconcile seam (T12's); `run_reconcile_sweep` and its deletion (T13/T14's);
`is_running`/finished-check logic (T10's); the epoch handling T11 landed.

**Conventions** — repo `CLAUDE.md`: adapter-local reasoning stays adapter-local;
`CONTRACT` blocks stay in sync with the behavior they describe; cite spec
R-numbers, never renumber; `make build && make test && make clippy && make fmt`
clean.

**Skills to read and apply** — `code-quality`, `writing-unit-tests`.

**Acceptance — done when**:

1. The falsification test drives the real `run_sse_loop` through a reconnect with
   two listed sessions, one of which returns 5xx persistently on its message
   endpoint, and proves: (a) the healthy session's resync observation publishes;
   (b) the failing session publishes no replacement observation and keeps its
   prior snapshot; (c) a second `/api/event` subscription opens without waiting
   for the failed endpoint to recover.
2. That test distinguishes **global list failure** (still retries the whole
   resync, no subscription) from **selective message failure** (skip only that
   session) — the existing control-flow test at `mod_tests.rs:854-890` is
   updated to that distinction rather than deleted.
3. A session whose fetch fails is not admitted as newly tracked during that
   attempt.
4. `client.md` R4 and the function doc comment describe the partial behavior
   truthfully.
5. No change to permission-lane code, the sweep, or `is_running`.
6. `make build && make test && make clippy && make fmt` all clean.

**Gate** — report-only (refine-loop) — this is a correctness fix on the
reconnect path with a live blast radius; not eligible for review-skipping.

**Dependencies** — after T12 (shared write surface in `opencode/mod.rs`), before
T13. T13 remains blocked until this gates.
