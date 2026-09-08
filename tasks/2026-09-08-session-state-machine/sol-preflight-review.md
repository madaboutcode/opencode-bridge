# Sol Preflight Review — Session State Machine

Date: 2026-09-08
Status: **review complete; all findings disposed before Scoping**

## Verdict

Ready to enter Conductor Scoping, but not ready for Scoping sign-off or task
decomposition. The architecture is directionally strong, but the reviewer
found contract gaps that could leave attention permanently wrong, resurrect
stale tool state, or exhaust bounded admission.

## Blockers reported by Sol

1. **Human-wait resolution vocabulary is incomplete.** The canonical model has
   no attention-resolution fact, while Claude admits `PermissionDenied` and
   `ElicitationResult`. The current generic rule only clears a wait on a
   matching successful tool terminal. Scoping must either define an
   evidence-qualified ID-specific resolution or explicitly narrow the Claude
   contract.

2. **Duplicate signals for one human interaction are not coalesced.** The
   captured Claude flow is `AskUserQuestion PreToolUse` followed by a no-ID
   `PermissionRequest` and `Notification`. The one-wait rule preserves the
   first wait, but does not define enrichment or text priority. In addition,
   `claude.md` R13 says `AskUserQuestion` has no permission gate, directly
   contradicting the capture. Define mapper-side coalescing or same-wait
   enrichment and correct that factual statement.

3. **An uncorrelated wait has no safe retirement rule.** Because human
   attention outranks open turns/tools, a stale uncorrelated permission or
   notification wait could remain `NeedsYou` across later real activity and be
   heartbeat-refreshed by a separate open lifecycle. Scoping must either define
   a conservative evidence-backed boundary or exclude this workflow from the
   supported release.

4. **OpenCode arrival ordering does not address replayed SSE.** A private local
   operation sequence orders receipt but does not by itself prevent a replayed
   start/called pair after success from reopening a tool. Duplicate start,
   duplicate terminal, reconnect replay, and tool-ID reuse semantics need a
   contract and tests.

5. **`SessionObserved` is underspecified.** REST discovery must represent an
   observed running turn without claiming an actual turn-start event. Define
   observed-open versus event-started state, terminal merge rules, absent-field
   semantics, timestamp basis, idempotency, and heartbeat effects.

6. **Indefinite retention and the 1,024-machine cap can combine into admission
   exhaustion.** This challenges a settled product decision that missing
   terminals may remain active indefinitely, so Scoping must not silently
   reverse it. It must instead document the accepted availability consequence
   or obtain approval for a separate administrative/stale-state recovery rule
   that does not conflate removal with `W`.

7. **“Accepted real event” is ambiguous.** Distinguish raw ingress acceptance,
   adapter fragment retention, canonical commit, unsupported semantic input,
   and capacity rejection. State exactly which cases advance
   `activity_revision` and publish.

8. **Claude action rendering conflicts with the bounded-envelope wording.**
   The design renders structured actions after the envelope, while R14 says
   serialized JSON is never parsed back into structured data. Choose and
   specify one boundary: safe bounded parsing in the mapper, or pre-rendered
   allowlisted semantic fields.

## Important non-blockers

- Reconcile whether predecessor invalidation occurs at detail request start or
  accepted response commit.
- Reconcile R4's “paginated” session list with the design's unpageable/capped
  `limit=500` treatment.
- Define whether one question-tool start emits one canonical event that creates
  both tool and wait state, or multiple events committed atomically.
- Define duplicate-ID and unknown-terminal idempotency.
- Define whether heartbeat clocks advance only after successful sink delivery,
  including backpressure behavior.
- Define wall-clock rollback, monotonic scheduling, and revision-overflow
  behavior.
- Settle current-action behavior when a tool or turn terminates.
- Refresh evidence labels for the captured successful Claude `Stop` and normal
  `/exit` `SessionEnd`, without generalizing beyond that run.

## Required Scoping disposition

The Conductor should classify each item as one of:

- correct before implementation;
- preserve an already-settled foundation and make its consequence explicit;
- defer with a bounded scenario and promotion trigger; or
- reject with rationale.

Do not treat this review as authorization to reverse the settled heartbeat,
missing-terminal, one-wait, or dismissal decisions.

## Dispositions completed before Scoping

### 1 — Human-wait resolution vocabulary

Accepted and resolved narrowly. The canonical vocabulary now includes an
ID-specific `HumanAttentionResolved` fact. It clears only a wait carrying the
same tool ID and never closes the tool. Claude maps ID-bearing
`PermissionDenied` and `ElicitationResult`; no-ID resolution remains deferred.

### 2 — Duplicate Claude attention signals

Accepted and resolved with adapter-private correlation. Captured `prompt_id`
plus tool name links a no-ID permission to an accepted open tool only when the
candidate is unique; notification uses a unique prompt candidate. Same-ID
signals coalesce, primary question/request content is not downgraded by generic
notification text, and ambiguous parallel cases remain uncorrelated. The false
R13 statement that `AskUserQuestion` has no permission signal was removed.

### 3 — Uncorrelated wait poisoning

Accepted and bounded at direct lifecycle evidence. A new turn or explicit turn
end retires an uncorrelated wait without closing tools; a new correlated wait
supersedes it; unrelated parallel tool activity does not clear it. The
heartbeat wording now says a wait alone creates no eligibility, while another
open lifecycle may still republish the complete projection.

### 4 — OpenCode SSE replay and duplicates

Accepted. OpenCode now uses captured per-session `durable.seq` as a strict
source watermark before fragment/canonical mutation, separately from its local
REST-operation fence. Replayed/decreasing frames are dropped; gaps trigger
REST refresh without invented events. Duplicate start/terminal reducer
semantics are explicit and idempotent. In-place sequence reset remains
unsupported until evidenced.

### 5 — `SessionObserved` merge semantics

Accepted. The design now defines keep/set/clear field operations and explicit
no-turn-fact/open-now/closed-now observations. Exact event-start basis wins;
otherwise the first observed-open time is retained across identical polls.
Terminal observations close only the turn, and failed/unknown fields preserve
prior state.

### 6 — Retention and admission exhaustion

Accepted as a credible concern but rejected as an implementation blocker under
the settled contract. Automatic eviction, destructive dismissal, or an
unevidenced TTL would reverse explicit decisions. Capacity rejection is now
diagnosable and retryable; Gone or process restart frees state. The production
risk is recorded in `deferred.md` with a promotion trigger.

### 7 — Meaning of accepted external event

Accepted and resolved at the canonical commit boundary. Raw parse success is
not enough: malformed/unsupported input, stale replay, adapter-only fragments,
and failed admission do not count. Every valid canonical external event that
reaches an admitted machine advances revision once, including semantic no-ops
and invariant/bound refusals. A human-blocking tool start creates tool and wait
atomically in one event.

### 8 — Claude action-rendering boundary

Accepted as a specification error, not an architectural defect. Existing
tested behavior transiently parses already-bounded `tool_input` inside the
Claude adapter and retains only rendered text. The specs/design now permit
that exact operation, require fallback on invalid/truncated JSON, and continue
to forbid parsed/raw JSON from shared state, logs, or core snapshots.

## Non-blocker dispositions completed before Scoping

### Detail-fence wording

Resolved with blocker 4: starting a newer detail request invalidates older
responses; accepted response commit remains serialized.

### Session-list pagination wording

Accepted as a factual correction. R4 now says the adapter makes one
`limit=500` request with no cursor pagination and preserves the capped-response
no-absence rule.

### Current-action terminal behavior

Resolved without a new component. Tool and turn terminals retain the most
recent action; the next tool rotates/replaces it, and Gone removes it.

### Heartbeat publication commit

Resolved with prepare/enqueue/commit semantics. Publication clocks advance only
after successful complete-snapshot enqueue; sink failure stops the adapter and
does not roll back semantic state. Each scheduler pass emits at most one
heartbeat per due session.

### Timestamp and revision robustness

Rejected as build scope by the user. W keeps the existing snapshot timestamp
model; heartbeat deadlines use their existing internal monotonic timer. The
user accepts quitting/restarting agentgrid if a rare wall-clock anomaly affects
the display, rather than adding core receipt-clock state.

### Evidence ledger freshness

Accepted. The proposed/current-state documents now narrowly record the
successful question run's captured `SessionStart`, `UserPromptSubmit`, `Stop`,
and normal `/exit` `SessionEnd`, without generalizing all lifecycle ordering.
