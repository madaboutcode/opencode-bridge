# Decisions

## 2026-09-10 — Scoping resolution after advisor review

Considered / Chosen / Why / Limitations / Reversal, four items:

1. Spikes durability — Considered: leave at /tmp (referenced by source plan) vs copy into run dir. Chosen: copied `/tmp/spike_claude_invariants.py` and `/tmp/spike_opencode_lease.py` into `tasks/2026-09-10-liveness-lease/spikes/` before execution. Why: /tmp is not durable; the release bar depends on porting every named property from these files. Limitations: exact property count/names not independently verified against source plan's "13"/"2" claim — advisor will enumerate the exact list per-task in each Review Frame instead of trusting the prose count. Reversal: n/a, files now durable.

2. M1/M2 milestone boundary — Considered: original cut (M1 = shared mechanism minus write sites, M2 = Claude write site + Claude-specific behavior) vs advisor's recut. Chosen: advisor's recut — M1 now owns the complete shared lease mechanism including BOTH write sites (Claude's apply() site and opencode's accept_sse site) with heartbeat_tick's exclusion proven structurally; M2 narrows to Claude-adapter-only concerns (tombstones, Stale/Unknown degrade, duplicate-hook-event comment); M3 unchanged (opencode-adapter-only). Why: original cut split the single-write-site invariant — the one that matters most — across two milestones and two agent instances, so neither was accountable for it, and M1's exit evidence would have been synthetic-only (field exists, nothing writes it yet). Limitations: M1 is now larger and touches both machine.rs and mapper.rs. Reversal: if M1 proves too large for one task/reviewer pass, split along the two write sites but keep both in the same milestone (same reviewer, sequential tasks) rather than reverting to the original cross-milestone split.

3. Spec-sync timing (advisor Q2) — Considered: defer all spec/CONTRACT edits to M4 (original draft) vs land each module's CONTRACT/GUARANTEES/EXPECTS in the milestone that touches that module. Chosen: land per-module CONTRACT blocks in the milestone touching that module; M4 keeps only cross-cutting spec narrative (overview.md R3.4, claude.md R17, interactions.md R7.2, Stale-is-correct note) and final verification. Why: repo CLAUDE.md convention is spec changes land in the same change as the code, not a follow-up; the original draft would have left every intermediate milestone's behavior contradicting its own module's CONTRACT block. Limitations: none material. Reversal: none anticipated.

4. R7.2 scope (advisor Q3) — Considered: whether R7.2 needs a behavior change vs a clarifying note. Chosen: clarifying note only — current R7.2 text and both its existing consumers (shell/app.rs, shell/live.rs) already handle lease revocation correctly by construction; the source plan itself concedes this. Why: avoids a later "simplification" mistaking documented reasoning for new behavior to implement. Limitations: none. Reversal: if a reviewer finds a consumer that does NOT already handle this correctly, this becomes a real behavior-change task and R7.2's scope reopens.

## 2026-09-10 — SCOPING gate decision (approval)

APPROVAL: 2026-09-10, user (ajeesh) approved delivery-profile.md v2's material posture: (1) the two-field split (last_activity_at/last_semantic_change_at) is release-blocking non-negotiable — any implementation collapsing it back to one field is a correctness failure, not a style call; (2) findings premised on multi-user access, scale, concurrency, or persistence are rejected outright, never logged to deferred.md, since agentgrid has no such dimension today. Reversal trigger: agentgrid gains a multi-user/networked/persistent dimension, or the two-field split proves insufficient against evidence — either reopens this approval. Advisor signed off scoping with one addition: a prerequisite task (spike-properties.md, prose inventory of every property the two spikes prove, advisor-reviewed as a document) must land before M1 starts.

## 2026-09-10 — OC-P1 reassigned to M1

Considered: whether OC-P1 (rejected SSE frame never renews the lease) belongs to M3 (opencode-adapter-specific, matching the file it's proven in) or M1 (shared lease core).
Chosen: M1.
Why: PLAN.md's own M1 bullet already claims Fence::accept_sse's success path as one of M1's two shared write sites ("both write sites... Lands in session_state/machine.rs and opencode/mapper.rs's accept_sse"). The single-write-site invariant is only checkable if both write sites sit inside one milestone and one reviewer's field of view — splitting OC-P1 to M3 would leave that invariant owned by nobody, reproducing the original M1/M2 accountability gap the milestone recut fixed. Advisor-confirmed 2026-09-10.
Limitations: M1 is no longer "lands in machine.rs" alone — it spans machine.rs and opencode/mapper.rs's accept_sse success path. T01's contract must say so plainly, or a reviewer told M1 is "the shared core" may treat an opencode/mapper.rs diff as out-of-scope drift.
Reversal: none anticipated; this follows directly from PLAN.md's existing M1 boundary, not a new choice.

## 2026-09-10 — "target 1" rejected as finding

Considered: the source plan's Verification section says "targets 1-9" but the Claude spike file only labels targets 2 through 9 in comments/PROVEN prints — no "target 1" appears anywhere. spike-properties.md flagged this as an open question rather than resolving it.
Chosen: rejected as a coverage-gap finding; recorded as a known prose inaccuracy in the source plan, no task or further investigation needed.
Why: T00's inventory enumerated the spike files exhaustively and demonstrated it catches unnamed properties — it independently found two (CLAUDE-INV5, CLAUDE-TDUP). If a distinct "target 1" behavior existed in the spike, that same exhaustive pass would have surfaced it as an unnamed property, the way it did for INV5/TDUP. It did not. "Targets 1-9" is most likely a numbering artifact counting a pre-existing baseline, not a missing proof. Advisor-adjudicated 2026-09-10.
Limitations: none — this closes the question, not a deferral.
Reversal: none anticipated.

## 2026-09-10 — opencode receipt-time lease basis

Considered: whether opencode's `accept_sse` should set `last_activity_at` from an event-carried timestamp or from local receipt time, given CLAUDE-T3 proves Claude's lease basis rejects processing-time in favor of the event's own timestamp.
Chosen: receipt time (`Timestamp::now()` at frame processing) for opencode — confirmed correct and deliberate, not a CLAUDE-T3 deviation.
Why (three reasons, advisor-authored 2026-09-10):
1. No per-frame emission timestamp exists on the opencode SSE wire (opencode-client's `Event` struct carries only `kind`/`session_id`/`seq`/`data` — confirmed by direct inspection of `opencode-client/src/sse.rs:24-29`). Receipt time is the only honest value available, not a choice made over a rejected better alternative — CLAUDE-T3's rejection doesn't transfer because Claude has a real per-event timestamp to reject processing-time in favor of, and opencode has none.
2. The resulting error is bounded and points the safe direction: under a drained backlog, a frame renews the lease at drain time rather than emission time, so the lease measures the drain and expires later than truth — late, not early, bounded by local SSE drain latency (seconds against a 45-minute bound). An early-erring basis would be dangerous (false demotion of a live session, the exact regression rule 2 already caught once); a late-erring one is not.
3. Opencode's expiry doesn't assert completion — it triggers a fenced resync against a queryable server (M3). A slightly late basis costs a slightly late question, not a wrong claim. This is why Claude's basis (no server to query, must degrade to Stale/Unknown on the basis alone) had to be the stricter one and opencode's didn't.
Limitations: reason 3 is a load-bearing coupling — M3's silence-timeout resync is what makes M1's receipt-time basis acceptable. If that resync path is ever removed, weakened, or degraded the way Claude's basis does, the asymmetry stops being benign. M3's task must record this explicitly in the resync trigger's code comment, alongside the existing note about reusing `begin_detail_refresh`/`can_commit_detail`.
Reversal: promotion trigger recorded in deferred.md.

## 2026-09-10 — health.rs clippy fix

Considered: `make clippy -- -D warnings` cannot pass repo-wide on this branch due to 6 pre-existing `let_unit_value` errors in `crates/dashboard/src/health.rs`, outside every milestone's owned files — a conflict between the delivery profile's release bar (clippy must pass) and its own scope boundary (unapproved scope is a correct-now finding), flagged by the advisor as its own drafting gap.
Chosen: fix it now as a standalone mechanical commit, per user approval (2026-09-10) of the advisor's recommended option over amending the release bar.
Why: mechanical, reversible, six-line fix (removing pointless `let _ =` bindings on `watch::Sender::send_modify`'s unit return). Leaving it red means M4's final verification can never be clean and every future run on this repo inherits the same conflict.
Limitations: none — verified independently (`cargo build --workspace`, `cargo test -p dashboard --lib` 653 passed, `cargo clippy --workspace --all-targets -- -D warnings` clean, `rustfmt --check` clean on the touched file) before committing.
Reversal: none anticipated.

## 2026-09-10 — M1 exit criterion re-cut (T01b scoped)

Considered: M1's original exit criterion ("provable by driving the machine directly") was satisfiable by a correct-but-never-called machine — T01 built category()/displayed_last_updated() correctly but nothing in production calls them; attention() (the actually-published AttentionState) doesn't consult category() at all, and heartbeat_tick_inner republishes a frozen cached projection gated by a stale boolean never re-evaluated by time. Confirmed by direct code inspection (zero non-test/non-doc call sites of category()/displayed_last_updated(); #[allow(dead_code)] comments in machine.rs admitting "not yet wired ... later milestone").
Chosen: advisor-authored re-cut (2026-09-10). M1 stays open (not signed off); a new task T01b is added inside M1 (not renumbered) to wire the republish path to actually re-derive liveness from `now`. M1's exit criterion is replaced: "a session that goes fully silent stops being published as Running within MAX_LIFETIME, demonstrated through the actual republish path" — not "the machine returns the right answer when driven directly." M2 and M3 stay blocked until T01b's design lands, since M3's silence-timeout resync is itself a timer-driven expiry mechanism and should hang off whatever T01b builds rather than invent a parallel clock.
Why: the original criterion was satisfiable without the underlying defect being fixed — a bound declared in one place (the machine) that nothing enforces at the seam that matters (the heartbeat/republish loop the user's screen actually depends on). Advisor named this as its own drafting error, not a runner failure.
Limitations: T01b carries two hard constraints (both to be written into its contract once scoped): (1) re-derivation on the republish path must be a pure read of `now` against already-stored state — no mutable access, nothing on that path may write last_activity_at, preserving T01's compile-time single-write-site guarantee; if the implementer concludes mutation is unavoidable, that escalates to the advisor rather than being decided as an implementation judgment call. (2) a live regression risk: shell/app.rs's differs_ignoring_last_updated does a whole-snapshot equality check (everything except last_updated), so any synthetic-tick-driven AttentionState change would un-dismiss a dismissed tile (R7.2) — T01b's contract requires a test proving a dismissed session whose lease expires on a synthetic tick stays dismissed.
Reversal: none anticipated — this replaces the exit criterion going forward; T01's existing commit and gate report are unchanged and still referenced by id.

## 2026-09-10 — gate-report process fix (applies T01b onward)

Considered: gate reports' gate-report process. Occurred twice: self-declared incompleteness (an explicit "later milestone" code comment; an untested half of a Review Frame requirement) was known at task-gate time but didn't reach the advisor until a milestone review caught it.
Chosen: gate reports must include a dedicated section, before the accomplishments summary, that surfaces verbatim every `#[allow(dead_code)]`, every comment deferring work to a later milestone, and every TODO introduced by the task. If empty, the report must say so explicitly rather than omitting the section.
Why: this is the highest-value signal available to the milestone-review chair and was being compressed out of gate reports.
Limitations: none.
Reversal: none anticipated.

## 2026-09-10 — T01b preserve-foundation disposition reclassified: TurnBasis gating gap → M3 acceptance item

Considered: T01b's reviewer filed `SessionState::heartbeat_eligible`'s `TurnBasis::EventStarted` gate vs. `displayed_last_updated`'s ungated check as "preserve foundation... not a T01b finding; no action taken," reasoning both method bodies are pre-existing and untouched by T01b's diff.

Chosen: advisor reclassified this on review. Pre-existing-and-untouched establishes the code is old, not that the risk is old — T01b is the first caller anywhere to consume both methods together in one decision (whether to publish a correction, and what value it carries), so the coupling, not the bodies, is new. Disposition: add an acceptance item to M3's contract (FirstObservedOpen is REST-observed turn state, so the divergence is reachable only on the opencode side) — a `FirstObservedOpen` turn reaching expiry produces a corrective publication whose `last_updated` is the rule-5 fallback, or, if the two checks are proven to agree for every reachable basis, an assertion establishing that. Not filed to `deferred.md` — this is a required M3 acceptance item, not a deferred risk with a promotion trigger.

Why: if the two checks disagree for a `FirstObservedOpen` turn, the corrective branch can fire while `displayed_last_updated` still returns the heartbeat-driven value rather than the rule-5 fallback; `heartbeats.forget` then runs and nothing republishes again, so the session's final published `last_updated` stays pinned recent-looking and `W` counts from that inflated point — the `max(MAX_LIFETIME, W)` bound T01b exists to establish quietly degrades back toward the compounding case, for exactly this class of session.

Limitations: scope confined to M3 (opencode adapter) — `FirstObservedOpen` is REST-observed turn state, not reachable via Claude's hook stream.

Reversal: if M3 proves the two checks agree for every reachable basis, the acceptance item is satisfied by that proof rather than a behavior change.

## 2026-09-10 — T01c: R7.2 held, not reopened (required result, recorded)

Considered: whether T01c's `MAX_LIFETIME`-driven demotion (`shell/reclassify.rs`, `AttentionState::Running` → `Idle` past the lease bound, per the user's Stale-renders-as-Idle decision) triggers `decisions.md`'s "R7.2 scope" reversal condition (see the 2026-09-10 "Scoping resolution" entry, item 4: reversal trigger is "a reviewer finds a consumer that does NOT already handle this correctly").

Chosen: held, not reopened. T01c's whole mechanism lives inside `shell::reclassify::reclassify`, called only from `shell::app::App::render`, operating on a fresh `Vec<SessionSnapshot>` derived per frame — it never writes back to `self.live` and never calls `apply_events`/`differs_ignoring_last_updated`. No consumer of `differs_ignoring_last_updated` needed to change, because `attention` in the published, stored snapshot never changes on a synthetic render tick under this design (nothing is published at all on expiry — the demotion is render-only).

Evidence: `crates/dashboard/src/shell/app_tests.rs`'s new test `a_dismissed_session_stays_dismissed_through_its_lease_expiry` proves this structurally, not by showing a publication was harmless — only one `apply_events` call occurs in the whole test (inside the fixture, before dismissal); rendering again 8 hours later (past `MAX_LIFETIME`) triggers no further `apply_events` call, so `differs_ignoring_last_updated` is never even invoked for the expiry, and the dismissed tile stays dismissed.

Why this matters: this is the T01c-specific instance of R7.2 non-regression the source contract required as its own acceptance item (distinct from, and with more force than, T01b's own dismissal proof) — T01c is the task that changes `AttentionState` on a synthetic render tick with zero real harness activity, exactly the shape R7.2's original scoping decision worried about.

Limitations: none — this is a recorded result, not a new constraint.

Reversal: if a future task adds a second render-time demotion path that does write back to `self.live` or otherwise reaches `apply_events`, R7.2's scope reopens per the original entry's own reversal trigger.

## 2026-09-10 — T01c residual 1: publication.rs clippy fix (standalone, same shape as health.rs)

Considered: T01c's sanctioned widening of `AttentionState::Running` (+24 bytes for the new `LivenessBasis`) pushed the forbidden `session_state::publication::PublicationOutput` to 216 bytes, tripping `clippy::large_enum_variant`'s 200-byte default. The implementer's first attempt was a crate-wide `clippy.toml` raising the threshold to 256 — wrong convention (repo precedent for this exact lint, `claude/hook.rs`/`opencode/mapper.rs`, is a scoped `#[allow]`), wrong scope (a crate-wide config for a single site).

Chosen: delete `clippy.toml`; land a scoped `#[allow(clippy::large_enum_variant)]` on `PublicationOutput`'s definition in `publication.rs` as its own standalone commit, separate from T01c's — user-approved 2026-09-10, same treatment as the `health.rs` fix (`cd5da48`).

Why: mechanical, one line, matches existing repo convention exactly. Landing it standalone rather than folding it into T01c matters specifically because `publication.rs` is a file T01c's own contract fences off — the implementer correctly reached for a workaround rather than crossing that fence, and review caught the workaround's wrong shape. That is the boundary discipline working as designed, not overhead to route around: the fix lands through the door (a separate, appropriately-scoped commit) instead of the window.

Limitations: none.

Reversal: none anticipated.

## 2026-09-10 — T01c residual 2: pre-existing Idle-for-Stale publication accepted as documented known issue

Considered: v3's ruling that attention() must "decide through" the shared liveness function, taken literally, required publishing a value distinguishing Category::Stale from Category::Idle/Unknown whenever Running doesn't hold. Traced to a real, reachable scenario (see deferred.md) where this collides directly with the delivery profile's own non-negotiable ("no expiry path can publish Idle"): a genuine Publication::Snapshot through apply()'s normal path, not reclassify's render-only mechanism the profile's Stale-renders-as-Idle exemption was built around. Advisor confirmed on further tracing that this behavior is pre-existing — present before T01c, via the same fallthrough logic, merely made visible for the first time by a test T01c introduces adjacent to it — and is therefore not a defect this task introduced or must fix.

Chosen: contract narrowed to v4 (attention() consults the shared function only to decide whether to keep asserting Running; the non-Running case falls through to its pre-existing, unchanged branch logic). The resulting Idle-for-Stale publication in the masked-orphan-tool scenario is accepted as a documented known issue rather than fixed — user-approved 2026-09-10, choosing this over the alternative (a new task, T01d, adding a real distinct Stale data-level variant) given no current user-visible difference (Stale=Idle, already decided) and the run's stated overhead concern.

Why: open_tools itself is never mutated by the collision (rule 4 holds — a late real close still corrects the state); only the derived badge is optimistic, and it looks identical to genuine Idle under the user's own visual decision either way. Fixing it now would cost a full task cycle for zero observable effect.

Limitations: this is a real, load-bearing gap in the published data model, not merely a documentation nicety — a future consumer that needs to distinguish "genuinely finished" from "expired, unknown" at the data level (not just display) cannot rely on AttentionState alone. M4 must document this precisely, not just gesture at Stale being "correct behavior" — the sentence M4 is already contracted to write ("Stale under an unknown open tool or turn is correct behavior, not a bug") must be accurate to what the code actually publishes, per advisor's explicit instruction.

Reversal: promotion trigger recorded in deferred.md — any consumer needing the data-level distinction, or the Stale=Idle visual decision being revisited, reopens this as a real task (T01d's shape, already sketched above).
