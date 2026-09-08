# Delivery Profile — session-state-machine

**Status** — user-approved · version: 1 · approved: 2026-09-08 by Ajeesh (as drafted)

**Source facts** — proposed design (`tasks/2026-09-08-session-state-machine.design.md`), current architecture record (`docs/design/session-state-current.md`), question-tool capture (`tasks/spikes/2026-09-08-question-tool-events.md`), decision log (`tasks/2026-09-08-session-state-machine/decisions.md`), deferred log (`tasks/2026-09-08-session-state-machine/deferred.md`), Sol preflight review and dispositions (`tasks/2026-09-08-session-state-machine/sol-preflight-review.md`), dashboard specifications (`docs/specs/dashboard/`), and project CLAUDE.md files.

**Release context** — stage: initial build · users and scale: single developer (Ajeesh) using agentgrid TUI to watch Claude Code and OpenCode sessions; ordinary concurrency is roughly eight sessions across both harnesses · purpose: replace duplicated per-adapter session-state logic with one shared capture-backed reducer that correctly handles tool lifecycle, heartbeat freshness, human-attention semantics, and dismissal, while keeping wire interpretation and transport ordering adapter-private.

**Supported workflows** — these are the ordinary user-visible paths this release must make dependable:

1. **Claude session lifecycle.** Session start through prompt, ordinary tool calls, stop, and session end. Captured wire shapes are accepted by the corrected decoder; the current three parser drops (no-ID `PermissionRequest`, `message`-field `Notification`, object-valued `PostToolUse.tool_response`) are fixed. [Captured payload / Parser type / Test fixture]
2. **OpenCode session lifecycle.** Execution start through tool calls (input.started + called join), execution terminal, and REST-observed session state. SSE source watermark prevents replay/out-of-order mutation. [Captured payload / Parser type]
3. **Claude `AskUserQuestion` successful completion.** ID-correlated start creates one open tool plus one human wait; matching `PostToolUse` closes the tool and clears the correlated wait. Intervening no-ID `PermissionRequest` and `Notification` coalesce into the same wait when uniquely matchable via `prompt_id` and tool name. [Captured payload, confirmed in 2026-09-08 spike]
4. **OpenCode `question` tool successful completion.** ID-correlated start through `session.tool.success` closes the tool and clears the correlated wait. [Captured payload, confirmed in 2026-09-08 spike]
5. **Parallel ordinary tool calls.** ID-keyed open-tool set; each tool closes only by its own terminal. Turn end does not close tools. [Design choice, settled; reducer tests protect ID isolation]
6. **Heartbeat freshness.** Open turns and open tools receive at most one synthetic complete snapshot per 30-second interval. A wait alone creates no heartbeat eligibility. Heartbeats do not advance activity revision or reopen dismissal. [Design choice, settled]
7. **Dismissal.** UI close stores the snapshot's activity revision. Heartbeats and unchanged observations stay hidden; the next accepted real event or changed external observation reopens the tile. Gone clears dismissal. [Design choice, settled]
8. **OpenCode REST session discovery.** REST observations use typed keep/set/clear field operations and explicit open-now/closed-now turn facts. Stale/superseded responses are fenced by the adapter-private operation sequence. [Design choice, settled; private fence rules are adapter-test obligations]
9. **Claude no-ID attention correlation.** A captured `prompt_id` plus tool name links a no-ID permission or notification to an accepted open tool only when the candidate is unique; ambiguity remains uncorrelated. Primary question/request text is not downgraded by generic notification text. [Design choice, settled]
10. **Subagent sessions.** Existing parent/child identity, projection, and W reclassification continue unchanged. Parent/child display promotion remains a core/render concern; the shared reducer does not interpret parent metadata. [Existing behavior preserved]

**Release bar** — the task acceptance criteria for this initial build:

- Specification amendments (design §10, seven items) are applied to the dashboard specs, reviewed, and committed before implementation begins.
- Claude decoder corrections accept the three previously dropped captured payload shapes.
- The canonical event model is a closed union with an evidence entry for every variant.
- The shared reducer passes contract tests for every rule in design §5 and every scenario in design §11.
- Both adapters produce correct session state under the supported workflows above.
- Heartbeat publication, activity revision, and dismissal interaction behave as specified.
- No regression in existing dashboard behavior (W, naming, parent/child projection, layout, rendering).
- `make build && make test && make clippy && make fmt` pass.
- Spec behavior changes are reflected in `docs/specs/` in the same change.

**Deferral posture** — these are credible concerns that may be known issues because they are outside supported use, bounded/recoverable, or belong to later evidence:

1. **Question-tool failure/cancellation.** Neither Claude `AskUserQuestion` nor OpenCode `question` failure or cancellation has been captured. The correlated wait remains until a lifecycle boundary (turn start, turn end, session end). Successful completion is the supported initial workflow. *Promotion trigger:* capture an actual failure/cancellation payload, or the user makes this path release-critical.

2. **Uncorrelated Claude permission resolution.** When `prompt_id` plus tool name identifies zero or multiple candidates, the permission wait stays uncorrelated and retires at a new turn, explicit turn end, stronger correlated wait, or session end. The worst case is a stale `NeedsYou` badge within one turn. *Promotion trigger:* capture the allow/deny sequences with enough fields to establish a safe resolution rule.

3. **Concurrent human waits.** A second simultaneous wait is rejected with a diagnostic; the first wait is preserved. No concurrent-wait UI is designed. *Promotion trigger:* actual capture demonstrates concurrent waits in a supported workflow.

4. **Claude parallel-tool ordering.** The reducer is correct for any delivery order (tested purely); the gap is whether the Claude wire delivers events in an order the mapper handles correctly. *Promotion trigger:* capture a parallel Claude tool run, or observe an ordering defect in use.

5. **Admission exhaustion.** At ordinary scale (~8 sessions), the 1,024-machine cap is far from reached. Recovery is restart agentgrid. Automatic eviction would reverse the settled no-eviction and non-destructive-dismissal decisions. *Promotion trigger:* observed capacity warnings, months-long uninterrupted operation requirement, or approved purge/stale-machine policy.

## Finding Disposition

- **Correct now** — captured Claude decoder drops (three shapes); specification amendments (seven items from design §10); any evidenced defect against the supported workflows above.
- **Preserve foundation** — opaque `SessionKey` identity boundary (no `SessionId` in shared code); closed canonical union (no harness-specific branches); `ExternalEvent` vs `ExternalObservation` cause distinction (dismissal semantics depend on it); adapter-private ordering fences (shared code has no transport knowledge). These seams are disproportionately expensive to retrofit and are recorded in `decisions.md`.
- **Defer with trigger** — the five items above in deferral posture, each with scenario, consequence, assumption, and promotion trigger in `deferred.md`.
- **Reject** — do not promote uncaptured failure/cancellation scenarios, alternative design preferences (base-class overrides, core event bus), or speculative eviction/TTL policies into required behavior.

**Interpretation note:** The supported workflows, release bar, and deferral posture above are drawn from the confirmed design decisions, captured wire facts, and Sol preflight dispositions. My own interpretation is limited to: (a) structuring these into the delivery-profile format, (b) stating the release bar as testable criteria rather than repeating design prose, and (c) characterizing the deferred items' worst-case consequences. I did not invent workflows, scale, or users beyond what the documents evidence.

**Amendment** — the advisor may propose changes, but material changes to supported workflows, risk posture, or non-deferrables require user approval and a `decisions.md` entry naming affected tasks and deferrals.
