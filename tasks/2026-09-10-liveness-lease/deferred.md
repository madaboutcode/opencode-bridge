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
