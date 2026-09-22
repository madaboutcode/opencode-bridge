# Agentgrid omp Harness — Scenarios

dtree slug: `20260921-2026-09-21-agentgrid-omp-harness-scenari`

## Tree

See [`tree-export.md`](tree-export.md), exported from the persisted decision tree. The tree deliberately leaves freshness ownership, ordering/reconnect authority, protocol compatibility, and health ownership as decision points rather than disguising them as implementation details.

## Scenario matrix

| Scenario | Preconditions / stimulus | Required observable result | Owner | Status |
|---|---|---|---|---|
| Clean startup | Configured socket absent; agentgrid binds | Listener accepts omp clients; omp health becomes available; other harnesses unaffected | Runtime/listener | Supported |
| Stale socket | Path names stale Unix socket | Safe replacement only after socket identity checks; non-socket paths are never deleted | Runtime/listener | Supported |
| Bind conflict or unsafe path | Live competing endpoint, regular file, symlink, permission failure, race | Omp monitoring unavailable/category-only; process continues for existing harnesses | Runtime/listener/health | Supported |
| New root attach | Valid hello and snapshot | One `(omp, native_id)` session, canonical project, complete snapshot | Wire + mapper | Supported |
| Two roots in one project | Two valid ids, same cwd | Two tiles/sessions; common project grouping does not merge identity | Mapper/core | Supported |
| Child attach | Valid child hello with parent id | Independent child session with `parent_id`; no inferred tree behavior | Mapper | Supported |
| Missing/invalid identity | Empty/oversized id, invalid cwd/timestamp, missing required field | Category-only rejection; no partial session or fabricated identity | Decoder | Supported |
| Valid snapshot update | Full snapshot after attach or heartbeat | Whole-state upsert; raw omp fields do not cross core boundary | Mapper | Supported |
| Duplicate snapshot | Same valid snapshot repeated | Idempotent visible state; no duplicate session | Mapper/core | Supported |
| Two live connections claim one id | Conflicting snapshots or old `bye` after takeover | Newer incarnation wins only under explicit source/epoch rule; old data/bye cannot terminate it | Lifecycle policy | Unresolved |
| Repeated/missing/out-of-order hello | Hello repeated, snapshot/bye before hello, or connection switches ids | Admission order and connection membership are explicit; invalid sequence is isolated | Decoder/lifecycle | Unresolved |
| Legitimate id reuse | New runtime reuses a retired native id | Requires source incarnation or an explicit no-reuse contract; no silent aliasing | Protocol/lifecycle | Unresolved |
| Multiplexed connection loss | One connection carries several ids and stalls/closes | Membership and loss scope are deterministic; one client cannot hide unrelated sessions | Listener/lifecycle | Unresolved |
| Timestamp anomaly | Equal/regressing/future-skewed source timestamp | Ordering/freshness does not blindly trust wall-clock values | Protocol/state policy | Unresolved |
| Semantic-invalid update | Admitted session sends invalid nested bounds, changed cwd/parent, or bad numeric values | Reject update without poisoning prior valid state | Decoder/mapper | Supported |
| Slow/closed core sink | Shared output channel is full/closed or adapter is shutting down | Adapter stops or drops according to bounded policy; no unbounded buffering or panic | Adapter/runtime | Unresolved |
| Agentgrid shutdown | Dashboard exits gracefully or is killed while clients are connected | Listener cleanup is ownership-safe; clients reconnect; no false terminal publication | Runtime/extension | Unresolved |
| Identity churn | Many ids and terminal tombstones accumulate | State/tombstone retention is bounded without allowing unsafe resurrection | Lifecycle policy | Unresolved |
| Local impersonation | Same-user or unauthorized client claims an existing id | Behavior follows explicit socket trust/authorization model; no accidental cross-session overwrite | Listener/protocol | Unresolved |
| Child before parent/orphan | Child hello arrives first or parent id is absent/reused | Preserve child independently; parent relation is metadata, not inferred state | Mapper/lifecycle | Supported |
| Multiple approval waits | Concurrent requests, unknown resolution, or reconnect during wait | Permission state reconciles from full snapshot; no stale wait survives a newer authoritative state | Extension/mapper | Unresolved |
| Out-of-order/late snapshot | Older record arrives after reconnect/newer state | Must not overwrite newer state; exact rule is a candidate decision | Mapper/state policy | Unresolved |
| Unknown record | Unknown type or extra fields | Unknown semantics cannot mutate state; compatibility behavior is explicit | Decoder | Unresolved |
| Malformed/truncated/oversized/invalid UTF-8 line | One bad client record | Bounded drop/close; later clients and sessions continue | Listener/decoder | Supported |
| Slow/flooding client | Client holds connection or sends records above bounds | Resource use bounded; unrelated clients continue | Listener | Supported |
| Explicit bye | Valid `session_bye` | Exactly one `Gone`; terminal identity cannot be resurrected by late old data | Lifecycle policy | Unresolved |
| Abrupt disconnect | Connection closes without bye | No false completion; observation becomes unavailable/stale after defined bound; reconnect can resync | Lifecycle policy/core | Unresolved |
| Reconnect | Same session sends hello then snapshot on new connection | Existing session is refreshed, not duplicated; full state reappears | Lifecycle policy | Unresolved |
| Listener restart | Agentgrid restarts while omp retries | Session reappears from hello/snapshot; no historical replay promise | Runtime + extension contract | Supported |
| Running | Snapshot reports active turn/tool evidence | `Running` with adapter-built liveness basis | Mapper | Supported |
| Idle | Snapshot reports completed/no active turn | `Idle` from source fact; silence alone never means completion | Mapper | Supported |
| Approval | Live approval request/resolution payload | Permission attention enters/exits deterministically if payload is verified and bounded | Extension + mapper | Unresolved |
| Interactive input | User input event | Prompt/activity updates; no inferred question wait without source fact | Extension + mapper | Supported |
| Heartbeat gap | No snapshot beyond freshness bound | Current truth is not retained forever; unavailable/stale semantics owned explicitly | Lifecycle policy/core | Unresolved |
| Child ends first | Child bye/loss while parent lives | Child lifecycle independent; no cascading parent Gone or usage inference | Lifecycle policy | Supported |
| Parent ends first | Parent bye/loss while child lives | Child remains independent until its own evidence; parent link may point to gone identity | Lifecycle policy/core | Supported |
| Graceful shutdown | Extension emits bye and stops timers | Terminal output once; client cleanup | Extension + lifecycle policy | Supported |
| Abrupt process death | No bye | Same as abrupt disconnect; no completion claim | Lifecycle policy/core | Supported |
| Known protocol | Expected v0.3 shape | Decode with explicit bounds | Decoder | Supported |
| Future/older protocol | Shape changes; no version field currently documented | Must reject safely or add explicit negotiation; never reinterpret silently | Protocol/decoder | Unresolved |
| Extension absent/unloaded | No omp client | Dashboard remains usable; omp absence is visible only through documented health/setup path | Runtime/rollout | Supported |
| Distribution/update | Extension copied, packaged, or updated | Distribution choice documented separately; adapter does not own installation | Release process | Unresolved |

## Envelope

| Scenario | Supported / Ignored | Reason | Re-entry condition |
|---|---|---|---|
| Cooperative push monitoring of active omp sessions | Supported | This is the requested first-class harness behavior and is already evidenced by the POC protocol. | — |
| Multiple concurrent root sessions and child sessions | Supported | Multiplexing and parent identity are explicit protocol requirements; conflation would corrupt the dashboard. | — |
| Complete snapshots, project grouping, attention, tools, usage, prompts, files, and metadata | Supported | These fields are the product goal and fit the existing provider-neutral snapshot boundary. | — |
| Explicit graceful shutdown and reconnect recovery | Supported, subject to lifecycle rule chosen in candidates | The extension emits bye and reconnect hello/snapshot; omitting recovery would leave visible stale state. | — |
| Malformed, boundedness, slow-client, and bind-failure isolation | Supported | A local monitoring failure must not stop other harnesses or corrupt stdout/core state. | — |
| Historical sessions when the extension was not installed | Ignored | The handoff explicitly defers JSONL file fallback; implementing it now changes source-of-truth and retention scope. | Re-enter when users require historical discovery or active sessions routinely start without the extension. |
| Subagent tree visualization | Ignored | Core snapshot already carries `parent_id`; the UI has no tree view and this work is harness ingestion, not layout redesign. | Re-enter when a tree interaction/rendering requirement is approved. |
| Token-level streaming display | Ignored | `message_update` is accumulated text per token and would add noise/transport load without a defined UI contract. | Re-enter when a streaming UX and bounded delta/snapshot contract exist. |
| Cost/dollar display | Ignored | Protocol carries cost internally but provider-neutral `Usage` is token counts; adding cost changes shared model and quota semantics. | Re-enter when a cross-harness cost product requirement exists. |
| Inferred question/needs-you state from silence or generic input | Ignored | Attention must be driven by harness fact, not prose or absence; current protocol only gives an explicit permission kind. | Re-enter when omp provides a verified question/elicitation fact and desired mapping. |
| Pull/file fallback for first iteration | Ignored | Push is the architecture decision and offers richer real-time facts; a fallback is a separate source/reconciliation problem. | Re-enter when push adoption or historical recovery is measured as insufficient. |
| Unverified approval/input payload shape as a hard guarantee | Ignored until verified | The protocol explicitly marks approval events unverified; claiming support would bake an assumption into attention correctness. | Re-enter after an interactive live capture verifies payloads and resolution ordering. |
| Protocol negotiation/backward compatibility | Unresolved, not silently supported | The document says v0.3 but exposes no per-message version or negotiation. This may change decoder and rollout architecture. | Resolve before implementation if multiple extension versions must coexist. |
| Out-of-order/reconnect epoch semantics | Unresolved, not silently supported | Timestamps exist but no sequence/connection epoch exists; policy determines resurrection and consistency. | Resolve before implementation; candidate selection depends on it. |
| Freshness-to-Gone versus Unavailable/Stale | Unresolved, not silently supported | Existing core distinguishes retained substantive state from observation uncertainty; adapter-side expiry could violate that ownership. | Resolve before contracts and component decomposition. |
