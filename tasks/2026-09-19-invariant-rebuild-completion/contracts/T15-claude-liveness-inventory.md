# T15 — Claude-side liveness inventory (Milestone 4b groundwork)

**Contract version** — 1 (sealed)

**Gate** — bare (read-only investigation; no code change). Verdict line goes in
`gates/bare.md`; the artifact is `evidence/T15-claude-liveness-inventory.md`.

**Why this task exists** — PLAN's Milestone 5 (Invariant 4b) replaces Claude's
45-minute lease plus synthetic heartbeat with `kill(pid, 0)` PID liveness, under
the same two-step-deletion discipline as 4a (demote to a non-mutating checker,
observe, then delete) and the same no-review-skip constraint. T03
(`evidence/T03-ppid-live-test.md`) already confirmed a hook's `$PPID` is Claude
Code's own PID, so the design's fork point is resolved. Before a contract can be
cut for the work itself, this task establishes what exists today, what must be
subsumed by PID liveness, where the PID comes from, and how the deletion would be
falsified.

**Context** — goal: produce the inventory and the falsification plan that
Milestone 4b's task contract will be written against · who uses it: the conductor
(writing that contract) and its eventual reviewer (knowing what the change must
subsume) · scale: the Claude adapter and the shared state/publication paths it
touches · criticality: this is the second half of "zero periodic sweeps, zero
synthetic heartbeats", and its deletion has the same lost-attention-signal risk
as 4a's.

**Boundaries** — read-only. Answer each of these with file:line citations
(`crates/dashboard/src/claude/*`, `crates/dashboard/src/session_state/*`,
`crates/dashboard/src/shell/*`, and the specs under `docs/specs/dashboard/`):

1. **Current liveness mechanism.** Where the Claude-side lease and synthetic
   heartbeat are defined, who renews them, and exactly what expiry currently
   means — the `Stale` demotion path, the heartbeat republish path, the
   heartbeat tick loop, and the spec requirements that name them (`client.md`
   R1.7's "push-only" rule, `CLAUDE.md` R14/R17, `visuals.md`).
2. **Consumer inventory.** Every consumer of lease expiry, of the heartbeat, and
   of the push-only assumption: what changes or breaks if both disappear. Include
   display, publication, health, and the tests that currently pin them.
3. **PID availability.** Does anything today capture a process id from a Claude
   hook? If not, what carries one — the R14 hook field table — and what would have
   to change for `$PPID` to reach the adapter, or whether the adapter can obtain
   the pid another way. Name the exact field or shape, and say whether the
   envelope's current bounds/validation would admit it.
4. **Deletion falsification.** How a non-mutating checker would compare a
   `kill(pid, 0)` verdict against the lease-derived verdict, where divergence
   would be logged, and specifically how the **recycled-PID** case is detected (a
   dead session's pid reused by an unrelated process makes `kill(pid, 0)`
   succeed). State what evidence is cheaply available to disambiguate — process
   start time, command name via `ps`, hook recency — and what is not.
5. **Second-order risks.** A Claude process exiting with a turn in flight;
   subagent hooks; multiple concurrent Claude sessions; the shell-pipeline hook
   caveat already recorded in `deferred.md`; anything platform-specific that would
   matter for this product's single-machine envelope.
6. **Smallest next step.** Name what Milestone 4b's task contract should carry
   (subject, an owns-list sketch, an acceptance sketch) — or say what must be
   decided before a contract can be cut.

**must not touch** — no code, test, or spec changes. Do not re-run T03's live
`$PPID` experiment (already done; do not spawn or kill Claude processes). Read
files and reason only.

**Conventions** — repo `CLAUDE.md`: spec R-numbers are stable identifiers — cite
them, never renumber; the domain distinction between harness-reported fact and
render-time guesswork is load-bearing for liveness.

**Skills to read and apply** — none mandatory (investigation); `code-quality` only
if a conclusion would otherwise rest on an implementation detail rather than
evidence.

**Acceptance — done when** — `evidence/T15-claude-liveness-inventory.md` exists
and contains:
1. File:line-cited answers to questions 1-3, including an explicit statement when
   something does not exist today.
2. The full consumer inventory with a per-consumer disposition (subsumed by PID
   liveness / changes shape / disappears / unaffected), citing the code or test
   that pins each.
3. A concrete falsification plan for the recycled-PID case naming the available
   disambiguating evidence, and the checker shape that would detect the class of
   divergence the deletion risks.
4. The second-order risks, each marked blocking or bounded.
5. The smallest next step named, ready for the conductor to write the contract.
6. No file changed except this task's own evidence file, and no live Claude
   process started or signalled.

**Dependencies** — none; read-only, so it runs in parallel with anything.
Milestone 4b's implementation contract depends on this.
