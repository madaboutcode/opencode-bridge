# T11 — Reconnect-triggered full resync (staleness + admission)

**Contract version** — 3 (sealed). v1→v2: epoch-reset requirement corrected to
epoch-preserve (advisor's own error, caught during implementation before any code
was written against it). v2→v3: Review Frame replaced — v2's header claimed the
frame had been refreshed, but its expectation (2) still read "epoch reset",
contradicting v2's acceptance criterion 4; the advisor re-issued the frame and
added `docs/specs/dashboard/client.md` R1.7/R4 to this task's ownership with a
matching acceptance criterion (delivery-profile requirement that spec sync land
in the same change as the behaviour it describes).

**Review Frame (advisor, v3 — supersedes the v1-labelled frame; re-issued after
the epoch correction and the spec-scope addition)** — Context: T11 replaces
staleness/admission sweep roles with serialized reconnect resync; correctness
depends on REST completing before SSE subscription. This restart inherits
uncommitted, unreviewed work: treat all T11 changes as untrusted, not a reviewed
baseline. Expectations: prove serialization in control flow; preserve
tracked-session epochs while initializing only new admissions at 0; verify
wholesale replacement, disconnect-window admission, and fencing retained only for
named owners; tests must expose forbidden REST/SSE overlap and fencing bypass.
Depth: full—review all inherited and new work against v2, structurally and
behaviorally.

**Known, pre-existing boundary (advisor note, not a defect to chase):**
`client.list_sessions()` caps at 500 sessions (T08 observed exactly 500 on
the real server — the cap, not a coincidence). If the real server ever has
more than 500 sessions, a resync built on this call won't see all of
them. This is the same limitation cold start already has today — this
task's "treat it exactly like the first time" design inherits it rather
than introducing it. Reviewer: this is a known, accepted boundary: don't
spend a review pass re-discovering or re-litigating it.

**Context** — goal: replace `run_reconcile_sweep`'s staleness-correction
and new-route-admission roles with a single reactive mechanism: on SSE
disconnect+reconnect, tear down the old connection, run a full REST
resync using the same enumeration call cold start uses
(`client.list_sessions()`, `GET /session`, unfiltered by running state —
confirmed live to include finished sessions, T08), replace session state
wholesale from that result (Ajeesh's own stated design: "treat it exactly
like the first time"), then resubscribe to SSE · who uses it: Milestone
4a's core mechanism, the piece the advisor confirmed is a real
simplification over both the old sweep and the originally-planned
`/api/session/active`-only handshake — it eliminates the concurrent
REST/SSE race by construction rather than defending against it, *provided*
reconnect is serialized (see Boundaries) · scale: the adapter's connection
lifecycle plus its interaction with `SessionFence`/epoch/admission · criticality:
correctness-critical, both a staleness fix and an admission fix in one
mechanism; not eligible for review-skipping under any triage (advisor's
scoping ruling — this is safety-net replacement).

**Delivery profile** — `tasks/2026-09-19-invariant-rebuild-completion/delivery-profile.md`
version 1 · task override: none.

**Boundaries** — owns:

- `crates/dashboard/src/opencode/mod.rs`'s `run_sse_loop` (`366-424`) and
  its reconnect path (`health.set_reconnecting`, `412-422`): on
  reconnect, instead of just calling `client.events()` again, first run a
  full `list_sessions()` resync and replace state, *then* re-establish the
  SSE subscription. **Serialization invariant (advisor's explicit
  requirement, load-bearing, must be named in code comments not just this
  contract):** the REST resync must fully complete — including
  determining each session's actual running/finished status via T10's
  corrected `is_running()`/finished-check — before the new SSE
  subscription begins. The two channels must never be concurrently active
  during a reconnect; that non-concurrency is what makes "replace state
  wholesale" safe without fencing. If a future change makes reconnect
  concurrent with an in-flight resync, the correctness argument this task
  relies on no longer holds — name this explicitly in the module's
  `CONTRACT` block.
- **Epoch handling on resync (Invariant 2 interaction — corrected in v2,
  advisor's own v1 requirement was wrong):** an already-tracked session's
  epoch counter is **preserved** across resync, not reset — resetting it
  would make the shared state machine's `current_turn_epoch` (which only
  ever moves forward) exceed the reset counter's future stamps, causing
  every subsequent event for that session to be silently rejected as
  stale. The serialization invariant already makes a reset unnecessary:
  no stale event from the old connection can arrive after a serialized
  reconnect, so there is no race for an epoch reset to defend against. A
  **newly-admitted** session (not previously tracked) still starts at
  epoch 0, the same as cold start — this only applies to sessions that
  already had a live epoch counter before the disconnect. State this
  reasoning in code, don't just implement the distinction silently.
- **Admission via the same call:** any native session id in the resync's
  `list_sessions()` result that isn't yet tracked gets admitted the same
  way `admit_route` does today (`mod.rs:260-264`) — this task subsumes
  that responsibility for the reconnect path; `run_reconcile_sweep`'s
  standing periodic admission loop becomes T13/T14's territory to retire,
  not this task's to touch directly.
- **Remove now-dead fencing/watermark code**: `SessionFence`'s pieces that
  exist solely to protect against concurrent REST-vs-SSE writes
  (`operation_seq`, `begin_sweep_at`, the pre-fetch-snapshot dance) —
  once reconnect is serialized, this concurrency cannot occur on the
  reconnect path. Remove rather than leave dormant (advisor: dead fencing
  logic invites a future reader to assume the concurrency still exists).
  If any of this machinery is still load-bearing for a *different* caller
  (e.g., `run_reconcile_sweep` itself, before T13/T14 retire it), keep it
  for that caller only and name the remaining owner in a doc comment —
  don't remove something still in active use elsewhere.
- **Spec sync for the behavior this task lands (advisor ruling, v3):** owns
  `docs/specs/dashboard/client.md` R1.7 and R4 — those requirements must
  describe the reconnect-resync behavior this task introduces. They must stay
  **truthful about coexistence**: at this task's commit the 60-second sweep
  still runs, so the spec must not claim the sweep has been removed, and must
  not present the sweep as the durable replacement design either. T13 updates
  any state-mutating-sweep claim when the sweep becomes a non-mutating
  checker; T14 removes the obsolete periodic-sweep wording when it lands;
  Milestone 6 is the final consistency audit, not the first synchronization
  point.
- **Files this task may stage at commit** (explicit owns list — the working
  tree also holds deliberately unrelated modifications that must not be
  staged): `crates/dashboard/src/opencode/mod.rs`,
  `crates/dashboard/src/opencode/mod_tests.rs`,
  `crates/dashboard/src/opencode/mapper.rs`,
  `crates/dashboard/src/opencode/mapper_tests.rs`,
  `docs/specs/dashboard/client.md`, plus this task's gate report and
  `deferred.md`. Not this task's: `Makefile`, `dev/`,
  `crates/opencode-client/examples/raw_event_tap.rs`.
- **Acceptance test for the absence of fencing** (advisor's explicit ask):
  a test asserting the reconnect path's resync does *not* go through any
  fenced/watermarked path — i.e., it uses the same ingestion shape cold
  start uses. This is insurance against a future change silently
  reintroducing concurrent REST+SSE without noticing the fencing was
  deliberately removed.

must not touch: permission-lane reconciliation (T12's territory);
`run_reconcile_sweep`'s own deletion (T13/T14's territory — this task
replaces two of its three roles but does not delete the function itself,
since the third role, permission reconciliation, still needs it or its
replacement until T12 lands).

**Conventions** — repo `CLAUDE.md`: core never sees raw harness wire
format; adapter-local reasoning stays adapter-local; `CONTRACT` blocks
kept in sync with the behavior they describe — this task's serialization
invariant and epoch-reset reasoning belong there, not only in this
contract; `make build && make test && make clippy && make fmt` clean.

**Skills to read and apply** — `code-quality`, `software-design`,
`writing-unit-tests`.

**Acceptance — done when**:
1. On SSE disconnect+reconnect, a full REST resync runs before the new
   SSE subscription begins (serialization invariant enforced and
   tested — a test that a resync-in-progress reconnect cannot have a
   concurrently active new SSE subscription).
2. State is replaced wholesale from the resync result, using T10's
   corrected finished-check, not the unreliable `outcome`/`time.idle`
   fields alone.
3. A session admitted via this resync that wasn't previously tracked is
   correctly admitted, including one whose entire turn completed during
   the disconnect window (T06's falsification case — reproducible via a
   test using `list_sessions()`'s full-history behavior, not
   `/api/session/active`'s active-only behavior).
4. Already-tracked sessions preserve their existing epoch counter across
   resync; only newly-admitted sessions start at epoch 0 (via a fresh
   `SessionKey`, same as cold start). The reasoning — the serialization
   invariant makes an epoch reset unnecessary, and resetting would cause
   false-stale rejection of an already-tracked session's future events —
   is stated in code, not just assumed.
5. `SessionFence`'s REST-vs-SSE concurrency-defense fields/methods
   (`operation_seq`, `begin_sweep_at`, pre-fetch-snapshot dance) are
   removed from this path — kept only if still used by
   `run_reconcile_sweep` itself, with the remaining owner named.
6. A test asserts the reconnect-resync path does not use any
   fenced/watermarked mechanism.
7. `make build && make test && make clippy && make fmt` all clean.
8. No change to permission-lane code or to `run_reconcile_sweep`'s own
   deletion (that's T13/T14).
9. `docs/specs/dashboard/client.md` R1.7 and R4 describe the reconnect-resync
   behavior landed here, stay truthful that the periodic sweep still runs at
   this commit, and do not present the sweep as the durable replacement design
   (advisor ruling, v3).

**Gate** — report-only (refine-loop) — not eligible for review-skipping
under any triage (advisor's scoping ruling).

**Dependencies** — T10 must gate before this task's implementer starts
(advisor's explicit condition — this task's finished-check depends on
T10's corrected mechanism). Sequenced after T10, before T13.
