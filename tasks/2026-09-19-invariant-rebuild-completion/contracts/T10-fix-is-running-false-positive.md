# T10 — Fix `is_running()`'s false-positive on the live server

**Contract version** — 1 (sealed)

**Review Frame (advisor, v1)** — Context: live correctness defect —
`is_running()` always returns true for REST-derived sessions because the
fields it reads never populate on the actual server; the fix introduces a
new dependency on message data with a cost tradeoff the implementer must
resolve and justify. Expectations: (1) design-tension resolution is
reasoned in the gate report, not silent — what does the chosen approach
fetch, when, and why is the cost acceptable; (2) no false negatives — a
genuinely running session (no messages yet, mid-turn, absent `finish`
field) must not be misreported as finished; (3) both call sites use
identical corrected logic; (4) live verification confirms both directions
against the real server. Depth: full on design-tension reasoning and
false-negative edge cases; mechanical on two-site convergence and build
cleanliness.

**Context** — goal: `is_running()` (two identical copies:
`crates/dashboard/src/opencode/mod.rs:792`,
`crates/dashboard/src/opencode/mapper.rs:2162`) decides `outcome.is_none()
|| time.idle.map(...).unwrap_or(true)` — on Ajeesh's actual running
opencode2 server (`beta-17823`, confirmed via `opencode2 --version`,
not a test artifact), `outcome`/`time.idle` never populate at all (T08:
0/500 real sessions), so this always evaluates `true`. Its call site at
`mapper.rs:2101` uses the result to choose `ObservedTurn::OpenNow`
(Running) vs. `ClosedNow` (finished) for every REST-derived observation —
meaning any session the dashboard learns about via REST (cold start,
detail-refresh, the current sweep) is reported Running even if it finished
long ago. A session already being watched live via SSE still closes
correctly — this only affects REST-derived observations. Direct violation
of this run's own non-deferrable release bar ("no false state") · who
uses it: fixes a live defect now; also the corrected signal Milestone 4a's
T11 (reconnect resync) depends on for its own finished-check · scale: two
call sites, one underlying signal to replace · criticality: correctness
fix in the exact `ObservedTurn`-construction path — reviewed, not
mechanical.

**Delivery profile** — `tasks/2026-09-19-invariant-rebuild-completion/delivery-profile.md`
version 1 · task override: none. Release bar: "No false state" names this
defect class directly.

**Boundaries** — owns: `crates/dashboard/src/opencode/mod.rs` (`is_running`,
`792`, and its own call sites `246`, `535`), `crates/dashboard/src/opencode/mapper.rs`
(`is_running`, `2162`, and its call site `2101`), and whatever
`crates/opencode-client/src/opencode.rs` change is needed to fetch the
signal this task settles on (T08 confirmed a session's latest message's
`finish` field — e.g. `"stop"` — reliably indicates completion even when
`outcome`/`time.idle` don't populate: `evidence/T08-list-sessions-completed-shape.md`
lines 61-88).

**Design tension to resolve, not to skip past:** today, message history is
only fetched for sessions `is_running()` already says are *not* running
(`mod.rs:246`'s comment: "a running session's card never shows final
assistant text... so there's no reason to pay for the extra `GET
/message` call on every sweep of every running session"). If the
finished-check itself now needs message data, fetching full message
history for every session on every observation reintroduces the exact
cost that comment was written to avoid. Before implementing, check
whether `crates/opencode-client/src/opencode.rs`'s `list_messages` (or
the underlying `GET /session/{id}/message` endpoint) supports fetching
only the most recent message cheaply, or whether some other
already-fetched, cheap field can gate when the more expensive check is
needed (e.g., only re-check via message data when `time.updated` changed
since the last known-good observation). Justify whatever approach is
chosen in the gate report — this is exactly the kind of judgment call a
reviewer should see reasoned, not assumed.

must not touch: no change to Milestone 2's epoch mechanism; no change to
the permission-lane code paths (T12's territory); do not touch
`run_reconcile_sweep`'s overall structure beyond what's needed for this
fix's call sites — T11 replaces that function's role, not this task.

**Conventions** — repo `CLAUDE.md`: core never sees raw harness wire
format (this fix stays adapter-local, consistent with existing
`is_running` placement); every `GUARANTEE`/`EXPECTS` violation gets a
test; `make build && make test && make clippy && make fmt` clean before
this gates. Live-verify the fix against the real opencode2 server (same
methodology as T08 — create a session, let it finish, confirm the fix
correctly reports it as not-running) before treating this as done; a unit
test alone doesn't establish the fix works against the actual field
behavior this task exists because of.

**Skills to read and apply** — `code-quality`, `writing-unit-tests`.

**Acceptance — done when**:
1. A session that has genuinely finished (confirmed via message-level
   `finish` data, or any other completion signal `list_messages`
   provides) is correctly reported as not-running, even when
   `outcome`/`time.idle` are both absent — verified against the real
   running opencode2 server, not only a unit test with synthetic data.
2. A session that is genuinely still running is not misreported as
   finished — no false negatives introduced by the fix.
3. The chosen mechanism's cost is addressed and justified in the gate
   report (see Design tension above) — not a silent full-message-fetch
   regression on every observation of every session.
4. Both call sites (`mod.rs:792`, `mapper.rs:2162`/`2101`) use the same
   corrected logic — no divergence between the two copies.
5. `make build && make test && make clippy && make fmt` all clean.
6. No change to epoch handling, permission-lane code, or
   `run_reconcile_sweep`'s overall structure.

**Gate** — report-only (refine-loop) — correctness-critical, live
production defect, feeds Milestone 4a's own mechanism.

**Dependencies** — none. Must gate before Milestone 4a's T11 implementer
starts (advisor's explicit condition — T11 depends on this task's settled
finished-check mechanism).
