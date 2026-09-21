# T01b — Wire the republish path to the lease (M1)

**Contract version** — 1

**Context** — T01 (`71e8f28`) built a correct lease/expiry machine
(`category()`, `displayed_last_updated()`) but nothing in production calls
either: `attention()` (the actually-published `AttentionState`) doesn't
consult `category()`, and `registry::heartbeat_eligible(key)`
(`registry.rs:305`) reads `next_heartbeat_due.is_some()` — a boolean the
machine only flips on an eligibility *transition* observed inside `apply()`
(`machine.rs:620-628`), using that event's own timestamp, never re-derived
against real elapsed time. A session with an open turn/tool that goes
fully silent keeps `next_heartbeat_due = Some(...)` forever, so
`heartbeat_tick_inner` (`publication.rs:548-585`) republishes the same
frozen `cached_projection` every 30s indefinitely — exactly the defect this
run exists to fix, now sitting downstream of 16 passing tests that never
exercise this path. Advisor-authored milestone re-cut, 2026-09-10 (see
`decisions.md`, "M1 exit criterion re-cut"): M1 is not signed off; this
task closes the gap before M1 can exit. `docs/specs/dashboard/overview.md`
R3.4 is the load-bearing spec fact this task's fix depends on: "`W` is the
sole screen-presence authority... a session renders as a tile only while a
snapshot update for it... is younger than `W`, regardless of what its
latest badge says." Fixing the lease so it actually ages out restores a
bound R3.4 already promises and the current heartbeat defeats — this task
does not need to change what badge a session shows (`AttentionState` is
untouched; see T01c, a separate M1 task, for the label) · who uses it: every
session tile's disappearance from the active display after a silent
harness stop, both harnesses · scale: local in-process state, no external
dependents · criticality: high — this is the actual fix; M1 cannot exit
without it.

**Delivery profile** — `tasks/2026-09-10-liveness-lease/delivery-profile.md`
version 2 · task override: none.

**Boundaries** — owns: `crates/dashboard/src/session_state/registry.rs`,
`crates/dashboard/src/session_state/publication.rs`; `machine.rs` only to
the extent of adding new `pub(crate)` **pure, read-only** query method(s)
that let `registry.rs`/`publication.rs` re-derive current eligibility and
the corrective `last_updated` value from an externally-supplied `now` —
no changes to `apply()`, `attention()`, `AttentionState`, or any existing
write site; new test code under `session_state/`. Must not touch:
`attention()`/`AttentionState`/`snapshot.rs` (no new variants — out of
scope, see T01c), `opencode/mapper.rs`, `claude/*`, `shell/app.rs` (the
dismissal mechanism itself is read-only ground truth for this task's tests,
not something this task edits).

**Conventions** — `make build && make test && make clippy -- -D warnings &&
make fmt` (repo `CLAUDE.md`). "Don't stats-pad." "Core never sees raw
harness wire format" — stays harness-agnostic, no branching on which
harness produced the event. Keep `CONTRACT`/`GUARANTEES`/`EXPECTS` blocks
in every touched module in sync with this change.

**Skills to read and apply** — `code-quality`, `writing-unit-tests`.

**Hard constraints (both mandatory — advisor-dictated 2026-09-10, not
negotiable inside this task):**

1. **Pure read, no mutation, on the republish path — scoped precisely.**
   The prohibition covers exactly two things: acquiring mutable access to
   a `SessionMachine` (i.e. reaching `apply()` or anything requiring
   `&mut SessionMachine`), and writing `last_activity_at` anywhere on this
   path. It does **not** cover mutating the `HeartbeatScheduler` —
   `heartbeats.forget(key)` and any scheduler-side rescheduling are the
   expected, intended mechanism for "at most one corrective publication"
   and are explicitly permitted. T01's single-write-site guarantee is
   currently enforced at compile time because the heartbeat path holds
   only a shared reference to the registry/machine while the write site
   needs `&mut self` on the machine — this task must not trade that
   guarantee away for implementation convenience. **If you conclude the
   fix is impossible without mutating a `SessionMachine` or writing
   `last_activity_at` on this path, stop and escalate to the advisor —
   that specific conclusion is not an implementation judgment call to make
   inside this task.**
2. **The corrective publication's only delta is `last_updated`.** On
   expiry, `heartbeat_tick_inner` publishes at most one final corrected
   snapshot whose `last_updated`/`freshness_at` falls back to
   `last_semantic_change_at` (T01's rule-5 fallback, already computed by
   `displayed_last_updated()` — wire that in rather than reimplementing
   it), then the session stops being heartbeat-eligible (no further
   republication without a new real event). Every other field of that
   snapshot must be identical to the immediately preceding published one —
   this is what keeps `shell/app.rs`'s `differs_ignoring_last_updated`
   (a whole-`SessionSnapshot` equality check excluding only `last_updated`)
   from returning `true` and un-dismissing a dismissed tile
   (`interactions.md` R7.2). This safety property holds only because the
   delta is exactly the excluded field — test it directly, don't assume it
   survives future edits silently.

**Acceptance — done when**
- A session whose lease has genuinely expired (per the machine's own
  now-aware expiry logic, already correct from T01) is no longer treated as
  heartbeat-eligible by the republish path, and `heartbeat_tick_inner`
  stops synthetically republishing it — demonstrated through the republish
  path (`heartbeat_tick`/`heartbeat_tick_inner`), not by calling
  `category()`/`displayed_last_updated()` directly.
- The corrective final publication (constraint 2) is proven by a test:
  its `last_updated` equals `last_semantic_change_at`, and a snapshot
  taken immediately before vs. immediately after that publication differs
  in `last_updated` alone (assert the rest of the projection is unchanged,
  or assert `differs_ignoring_last_updated`-equivalent logic returns
  `false` against the pair).
- **Dismissal regression test (required, not optional):** a dismissed
  session (`interactions.md` R7.2) whose lease expires and receives the
  corrective publication stays dismissed — drive this through
  `shell/app.rs`'s actual `apply_events`/`differs_ignoring_last_updated`
  path against the corrective snapshot, not a hand-rolled equivalent.
- Worst-case latency for a fully silent session's tile to leave the active
  display is `max(MAX_LIFETIME, W)`, not `MAX_LIFETIME + W` — demonstrated
  through the republish path with `MAX_LIFETIME` strictly greater than `W`
  (same requirement T01's Review Frame applied to CLAUDE-T7, applied here
  to the mechanism rule 5 actually protects).
- Constraint 1 is structurally enforced, not just tested where practical
  (e.g. the republish path's functions take `&SessionRegistry`/shared
  refs only, mirroring T01's `heartbeat_tick_inner` signature which
  already can't reach `apply()`'s `&mut self` — confirm this still holds
  after this task's changes, extend T01's `CLAUDE-T8A`-style guard if it
  needs to cover new code).
- **Gate report requirement (process fix, advisor-dictated 2026-09-10):**
  the gate report includes a dedicated section, before the accomplishments
  summary, listing verbatim every `#[allow(dead_code)]`, every comment
  deferring work to a later milestone/task, and every TODO this task
  introduces. If none, the report states that explicitly rather than
  omitting the section.
- **Late-close after expiry (added per advisor review, 2026-09-10):** a
  session whose lease expired and stopped republishing, which then
  receives a real matching close event, resumes correct publication with
  honest state — demonstrated through the republish path. This is the
  production-level counterpart to CLAUDE-SCN1/SCN2 (already proven at the
  machine level by T01); if it falls out for free from existing renewal
  logic, one assertion showing so is sufficient — it does not need new
  machinery.
- **Dead-code annotation hygiene (added per advisor review, 2026-09-10):**
  `displayed_last_updated()`'s `#[allow(dead_code)]` is removed (this task
  wires it in). `category()` stays unwired until T01c and keeps its
  annotation, but its comment must name `T01c` specifically, not "a later
  milestone" — T01c is a task inside this same milestone, and the old
  wording is now wrong. List both changes in the gate report's dead-code
  section (removed vs. renamed-and-retained), not just new dead code this
  task introduces.
- `CONTRACT`/`GUARANTEES`/`EXPECTS` blocks in `registry.rs` and
  `publication.rs` (and `machine.rs` if new `pub(crate)` methods are added)
  reflect all of the above.
- `make build && make test && make clippy -- -D warnings && make fmt`
  pass repo-wide (the pre-existing `health.rs` `let_unit_value` blocker the
  advisor's review flagged is already resolved — user-approved standalone
  fix, commit `cd5da48`, see `decisions.md` — so the repo-wide gate is the
  correct, currently-satisfiable requirement; no touched-files-only carve-
  out needed).

**Gate** — report-only (refine-loop).

**Dependencies** — T01 (landed, `71e8f28`).

## Review Frame

**Context** — T01 proved the lease correct but nothing in production calls
it. This task makes expiry reach the screen through the republish path, so
R3.4's `W` can age a silent tile out.

**Expectations** — republish path stays a pure read; T01's compile-time
single-write-site guarantee survives intact; at most one corrective
publication, differing from its predecessor in `last_updated` alone; a
dismissed tile survives it; latency is `max(MAX_LIFETIME, W)`.

**Depth** — Mutable `SessionMachine` access or any `last_activity_at` write
on this path is a correctness finding, not style. Confirm the dismissal test
drives the real `apply_events`/`differs_ignoring_last_updated` path and the
latency test runs `MAX_LIFETIME` > `W`. Mutating the heartbeat scheduler
(`forget`/reschedule) is expected and permitted — do not flag it.
