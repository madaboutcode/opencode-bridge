# T13c — Failed-observation truthfulness (no liveness inferred from absence)

**Contract version** — 1 (draft pending the advisor's Review Frame; not
dispatchable until sealed)

**Review Frame** — _(advisor's, pending)_

**Why this task exists** — T13a
(`evidence/T13a-reconnect-failure-adjudication.md` §2-§3) found that a failed or
omitted message observation reaches the mapper as `MessageFetch::Failed` (probe
error, `crates/dashboard/src/opencode/mod.rs:288-300`) or `NotRequested`
(omitted full fetch, `mapper.rs:1821-1830`), where it preserves text but treats
the turn as running and emits `ObservedTurn::OpenNow` (`mapper.rs:2142-2173`,
`2231-2238`). An actually finished session can therefore render as `Running` for
as long as its message endpoint keeps failing. That contradicts `client.md` R4's
own rule — "A failed, malformed, or superseded response changes nothing and
emits no snapshot or gone message" (lines 452-457) — and the delivery profile's
"No false state" bar. The advisor's ruling (2026-09-19): a separate pre-T13
correction task, not part of T13b, and not defer-with-trigger — required both by
"No false state" and for a trustworthy observation window (T13's checker must be
able to trust that an unavailable observation is not silently reported as
`Running`).

**Context** — goal: make an unavailable observation preserve the session's entire
prior committed state instead of inferring liveness from the absence of data ·
who uses it: the sweep path until its demotion, and the checker that watches it ·
scale: any session whose message endpoint fails while listing and SSE stay
healthy · criticality: release-bar "No false state"; this is the doc-visible
behavior a user sees when one session's endpoint misbehaves.

**Boundaries** — owns:

- `crates/dashboard/src/opencode/mapper.rs`: the failed/omitted message
  observation path (`1821-1830`, `2142-2173`, `2231-2238`) and its tests.
- `crates/dashboard/src/opencode/mod.rs`: the sweep's message-fetch skip/omit
  path (`288-300`) only as needed to stop manufacturing an observation from a
  failure.
- `crates/dashboard/src/opencode/mapper_tests.rs` / `mod_tests.rs`: the
  failed/partial observation tests.
- `docs/specs/dashboard/client.md` R4 (lines 452-468) — only if the existing
  text is ambiguous about "changes nothing" applying to the whole session state;
  R4 is the governing requirement, and this task's job is to make code match it.

Required behavior:

1. A failed or omitted message observation for an **already-tracked** session
   preserves that session's **entire** prior committed state — phase, attention
   state, text, open tools, wait — and derives no running-ness from the absence.
2. No snapshot is emitted and no `ObservedTurn::OpenNow` inference results from
   such an observation.
3. A session with **no prior established state** must not be admitted from a
   failed or omitted observation — unknown stays unknown, consistent with
   T13b's admission rule.
4. `SessionGone` semantics are unchanged (a gone session is still retired).
5. `client.md` R4's existing rule is cited as the governing requirement in the
   code or report; amend the spec only if ambiguity is what allowed the
   divergence, and say so.

**Known limitation to state in the gate report (not a defect to fix here):**
preserving prior state can show an actually running session as its last known
state while its endpoint fails. That is R4's deliberate semantics — a failed
observation is not evidence — and T13b's isolated retry lane is the recovery
path. If the implementer or reviewer judges the attention cost of that tradeoff
to be material, record it as a frame challenge rather than silently choosing the
other behavior.

**must not touch** — the reconnect resync and its retry lane (T13b's);
permission-lane reconciliation and its ordering seam (T12's);
`run_reconcile_sweep`'s own logic and deletion (T13/T14's);
`is_running`/finished-check logic (T10's).

**Conventions** — repo `CLAUDE.md`: adapter-local reasoning stays adapter-local;
`CONTRACT` blocks stay in sync with the behavior they describe; cite spec
R-numbers, never renumber; `make build && make test && make clippy && make fmt`
clean.

**Skills to read and apply** — `code-quality`, `writing-unit-tests`.

**Acceptance — done when**:

1. Falsification test: after a finished turn, a failed message fetch — both the
   probe-error path and the omitted-full-fetch path, separately — leaves every
   prior field intact and produces no `Running` snapshot.
2. A successful fetch after failures converges to the real state.
3. A never-tracked session whose fetch fails is not admitted.
4. `client.md` R4 is cited as the basis; the spec is amended only if it was
   ambiguous.
5. No change to the reconnect resync, T13b's retry lane, permission-lane code,
   `run_reconcile_sweep` or `is_running`.
6. `make build && make test && make clippy && make fmt` all clean.

**Gate** — report-only (refine-loop) — a state-truthfulness correctness fix; not
eligible for review-skipping.

**Dependencies** — after T13b (shared `mapper.rs` write surface), before T13. T13
remains blocked until this gates as well as T13b.
