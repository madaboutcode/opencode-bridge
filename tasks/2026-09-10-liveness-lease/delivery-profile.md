<!-- Instantiated at scoping. Drafted by the advisor from facts the conductor supplied;
     the user approves material release posture. Referenced by path, never pasted
     into spawn prompts. -->

# Delivery Profile — liveness-lease

**Status** — user-approved · version: 3 · approved: 2026-09-10, ajeesh — both flagged
clauses (two-field split as release-blocking non-negotiable; scale/multi-user/
concurrency findings rejected outright, not deferred) approved as stated.
Version 3 (2026-09-10) records the user's Stale-renders-as-Idle decision and
narrows the no-Idle bar to publication accordingly — see the release bar's
expiry clause. Version 4 (2026-09-10, user-approved) records one accepted
exception to that same clause — see it below. No other clause changed.

**Source facts** — `tasks/2026-09-10-liveness-lease-implementation.plan.md` (the
closed design, itself the product of multi-round adversarial review);
`tasks/2026-09-10-liveness-lease/spikes/spike_claude_invariants.py` and
`spike_opencode_lease.py` as the authoritative behavioral reference — the files
themselves, not the source plan's "13 and 2" prose count, which is known to
disagree with them; `docs/specs/dashboard/overview.md` R3.4,
`claude.md` R16-R17, `interactions.md` R7.2; repo `CLAUDE.md` (build/test/lint
gate, R-number stability, `CONTRACT` block convention, "don't stats-pad");
`tasks/2026-09-10-liveness-lease/PLAN.md` (boundaries, out-of-scope, milestones).
Nothing outside these is a fact for this run. No multi-user, tenancy, scale,
authorization, or persistence dimension exists in this codebase; do not
introduce one.

**Release context** — stage: defect fix against an already-closed design ·
users and scale: one developer, one local `agentgrid` TUI process, watching
however many local Claude Code / opencode sessions that developer happens to
be running; no network surface, no shared state, no concurrent writers ·
purpose: make the "bounded lease" that `overview.md` R3.4 already claims
actually exist, so a session tile stops reading "Running" for hours after its
harness went quiet, and so the spec stops contradicting itself
(R3.4 "bounded" vs. R17 "fresh indefinitely").

**Supported workflows** — the only user-visible path this release must make
dependable is: *a session's tile reflects a bounded, honest liveness claim.*
Concretely —
1. A session whose harness stops emitting (dropped terminal event, killed
   process, machine sleep) stops being vouched for within `MAX_LIFETIME`, and
   its displayed elapsed time becomes honest rather than pinned to "now".
2. A session with genuine ongoing activity — including one whose activity is
   many short tool calls — is **not** falsely demoted while that activity
   continues.
3. Reordered Claude `PostToolUse`/`PreToolUse` pairs self-correct in seconds,
   not in 45 minutes.
4. On opencode, an expired lease resolves by asking the server (fenced resync)
   rather than by guessing.
5. Dismissal (`x`) semantics are unchanged: a lease revocation must not
   un-dismiss a tile.

**Release bar** — this release is done when, and only when:
- Every task meets its own acceptance criteria and the five workflows above
  hold.
- Every property in the spike properties inventory
  (`tasks/2026-09-10-liveness-lease/spike-properties.md`, produced as this
  run's first task and advisor-reviewed) has a corresponding Rust test that
  exercises the new code path. The inventory, not the source plan's prose
  count, is the authority for what "every property" means. Passing
  pre-existing tests are not evidence.
- The two structural invariants are enforced by construction, not merely
  tested: (a) `last_activity_at` has exactly one write site per harness and
  `heartbeat_tick` is not one of them; (b) expiry revokes eligibility and
  never mutates `open_tools` or asserts a tool/turn finished.
- No expiry path can **publish** `Idle` or any other assertion of completion.
  Honest `Stale`/`Unknown` is the required outcome in the data, and the spec
  says so in words a later reader cannot mistake for a bug.
  Scope of this clause, narrowed 2026-09-10 by user decision: the bar governs
  what a session's stored, published state asserts. It does not govern the
  visual treatment of that state. The user chose that `Stale` sorts and
  renders identically to `Idle`, so an expired session is visually
  indistinguishable from a finished one while its elapsed time stays honest
  and its tile ages off at `W`. That is a deliberate product call, not a
  violation. What remains forbidden is a code path that *records* completion
  on the strength of expiry.
  **Accepted exception, user-approved 2026-09-10 (version 4).** One
  pre-existing path does record completion on the strength of expiry, and
  ships knowingly: a session with no open turn, whose only `open_tools`
  residue has independently expired, receiving an unrelated real event
  publishes `AttentionState::Idle` while `category()` reports `Stale`. This
  predates the run — `attention()`'s Running condition already gated on
  freshness — and T01c revealed it rather than causing it. Accepted because
  the display is identical either way under the Stale-renders-as-Idle
  decision above, and because rule 4 holds: `open_tools` is not mutated, so
  a late-arriving close still matches and still corrects. Recorded in
  `deferred.md` with its promotion trigger. **Not traded: M4's spec states
  this behavior plainly.** A spec that overstates its implementation is the
  defect this run exists to fix, and the run will not author a fresh
  instance of it.
- The specs amended by this run no longer contradict the implemented
  behavior, and `CONTRACT`/`GUARANTEES`/`EXPECTS` blocks in touched modules
  match.
- `make build && make test && make clippy && make fmt` passes.

Because the source design explicitly records *rejected* alternatives with
reasons, a deviation back into a rejected alternative is a correctness
failure against this bar, not a style disagreement. The named rejections:
removing the tracked entry on expiry; renewing the turn lease on the narrow
(`changed()`) field or on a fixed turn-open basis; making turn-boundary GC
load-bearing for correctness; unconditional residue-clearing on a
turn-terminal event; an ad hoc REST-apply path for the silence-timeout
resync.

There is no authorization, privacy, data-loss, or irreversible-corruption
dimension in scope: `agentgrid` holds in-memory display state about local
sessions and the bridge keeps no disk state (repo `CLAUDE.md`). The one
foundation worth protecting from retrofit cost is the two-field split itself
— collapsing `last_activity_at` back into a single freshness field is the
exact conflation that produced this defect, so the split is a non-negotiable
of this release even where a single field would look simpler.

**Deferral posture** — deferrable, with the stated assumption:
- **Tuning `MAX_LIFETIME`.** 45 minutes is a labeled estimate; the design
  says so and says why real durations are unrecoverable today. Assumption:
  a bound that is too generous is still strictly better than no bound.
  Promotion trigger: Claude ingress telemetry becomes available (blocked on
  the receive-path tracing work, already landed on `main`, plus a
  `make install`) and shows real tails that make 45m either useless or
  falsely eager.
- **Duplicate Claude hook events renewing the lease.** Detectable by
  `tool_use_id` match, deliberately not excluded. Assumption: Claude Code
  does not re-fire hooks for a given `tool_use_id` across 45+ minutes.
  Promotion trigger: observed evidence that it does. The fix would then be
  duplicate-id exclusion, never a switch to narrow-field renewal.
- **Confirming the original screenshot incident.** Out of scope by PLAN.md;
  the design stands on the R3.4/R17 contradiction alone. Consequence of
  deferring: reporting language must say "fixes a defect that produces
  exactly this symptom," not "fixes the observed incident."
- **Memory growth from expired-but-retained `open_tools` entries.** Honest
  unknown requires retaining them; GC at turn boundary is hygiene only.
  Assumption: a single local session cannot accumulate enough orphan
  entries to matter before the process restarts. Promotion trigger: an
  observed unbounded-growth report.
- **Anything about scale, concurrency, multi-process coordination, or
  persistence.** Not deferred — rejected. These are not properties of this
  system.

## Finding Disposition

- **Correct now** — evidenced defects against the release bar above, any
  reversion to a design alternative the source plan explicitly rejected, a
  spike property with no corresponding Rust test, a second write site for
  `last_activity_at`, and unapproved implementation scope beyond the five
  supported workflows.
- **Preserve foundation** — keep the two-field split and the single-write-site
  seam even where local code would read simpler collapsed; record the
  constraint in `decisions.md`. Do not build future behavior (duplicate-id
  exclusion, telemetry-derived tuning) on the strength of the seam alone.
- **Defer with trigger** — append a credible, bounded concern to `deferred.md`
  with scenario, consequence, assumption, and promotion trigger.
- **Reject** — scenario-free hypotheticals, alternative design preferences
  already adjudicated in the source plan, and any finding premised on scale,
  multi-user, or concurrency conditions this tool does not have.

Frequency alone never decides disposition. A reviewer may challenge this
profile with evidence that a real workflow or non-deferrable consequence was
misdrawn. Preserve contested classifications in the gate report; do not
silently downgrade them.

**Amendment** — the advisor may propose changes, but material changes to
supported workflows, risk posture, or non-deferrables require user approval
and a `decisions.md` entry naming affected tasks and deferrals.
