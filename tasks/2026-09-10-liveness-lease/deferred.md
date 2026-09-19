# Deferred findings

Item: CLAUDE-T5B — tool_use_id reuse within a session.
Scenario: two tool_use_id values collide within one session inside the 5-second tombstone TTL.
Consequence: a tombstone cancels an unrelated PreToolUse, so one genuinely open tool goes untracked and its veto is lost — bounded, self-correcting on the next turn, no corruption.
Assumption: Anthropic's tool-use-block ids are high-entropy and per-invocation — a property of an external system we observe but do not control.
Promotion trigger: any observed collision, or a change in how those ids are generated.
Note: the source design plan states this precondition as "verified" — the spike itself disclaims that (unasserted prose, not a proven property). The word "verified" must not propagate into spec text or any CONTRACT block landing in M2 or M4; it must be worded as a stated assumption with its consequence. Flagged for M2's and M4's Review Frames as a documentation-accuracy check.

Item: opencode `accept_sse` lease basis uses local receipt time, not event emission time.
Scenario: opencode's SSE wire format carries no per-frame emission timestamp; `accept_sse`'s write to `last_activity_at` (added by T01) necessarily uses `Timestamp::now()` at processing time.
Consequence: under a drained backlog, the lease measures drain time rather than event time — bounded lateness (seconds against a 45-minute `MAX_LIFETIME`), never earlier than true. Compensated by M3's fenced resync, which queries the server rather than asserting on a stale basis.
Assumption: local SSE drain latency stays small relative to `MAX_LIFETIME`.
Promotion trigger: opencode's API exposes a per-frame emission timestamp usable as a lease basis, or observed drain latency becomes non-negligible relative to `MAX_LIFETIME`.

Item: `LivenessBasis::new` (`crates/dashboard/src/snapshot.rs`) is `pub(crate)`, not mechanically restricted to `session_state::machine`.
Scenario: a future crate-internal caller other than `session_state::machine::SessionState::liveness_basis` (the one real construction site) or `snapshot.rs`'s own documented test fixture (`AttentionState::running_at`) constructs a `LivenessBasis` from invented inputs and calls `.category()` on it.
Consequence: the liveness *judgment logic* stays single-sited and correct (nobody can reimplement the `MAX_LIFETIME_MILLIS` comparison itself — fields are private, `category()` is the only reader), but the *inputs* to that judgment could be fabricated rather than drawn from real session state — a narrower risk than "a second implementation," bounded to whichever caller misuses it.
Assumption: Rust's visibility system cannot express "constructible only by `session_state::machine`" here — `snapshot` and `session_state` are sibling modules under the crate root, and `pub(in path)` requires the restricting path to be an ancestor of the defining module. `pub(crate)` is the tightest expressible form. Single-developer local tool; only the two documented call sites exist today, both audited in T01c's gate (`gates/T01c-report.md`).
Promotion trigger: any crate-internal caller other than the two named above constructs a `LivenessBasis`, or the module layout changes such that a tighter visibility form becomes expressible.
Source task: T01c.

Item: A session with no open turn whose only open-tool residue has independently expired (past MAX_LIFETIME on the tool's own started_at) can publish AttentionState::Idle via a genuine accepted event that renews last_activity_at generically without renewing that tool's own basis.
Scenario: turn closed/never opened, one lingering open tool whose own clock expired, an unrelated real event (e.g. a Notification) arrives and renews last_activity_at; LivenessBasis::category returns Stale (residue exists, not fresh, not idle_via_event), attention()'s non-Running fallback publishes Idle{last_semantic_change_at} — asserting genuine completion for a session whose true state is unknown/stale residue.
Consequence: the stored, published SessionSnapshot claims idleness where the honest answer is unknown. No display difference today (user decision: Stale renders identically to Idle). open_tools itself is never mutated by this — rule 4 holds, so a late-arriving real close for that tool still matches and corrects the state; only the displayed badge, derived from the published snapshot, is optimistic.
Assumption: confirmed pre-existing (present before T01c, via the same fallthrough logic that existed prior to this task) — T01c did not introduce this, it made it visible by testing adjacent to it. No current consumer of SessionSnapshot distinguishes 'genuinely idle' from 'expired residue, unknown' at the data level.
Promotion trigger: any consumer needs to distinguish genuine completion from expired-unknown residue at the data level, or the Stale=Idle visual decision (delivery-profile.md v3) is revisited.
Source task: T01c (found during implementation, ruled pre-existing and out-of-scope by advisor escalation ruling 2026-09-10; delivery-profile amended to v4 recording this exception).
