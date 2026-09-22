# Agentgrid omp Harness — Model

Spec: `tasks/agentgrid-omp-harness.handoff.md`; wire contract: `dev/omp-extension/PROTOCOL.md`; existing adapter boundary: `crates/dashboard/src/adapter.rs` and `crates/dashboard/src/claude/DESIGN.md`.

## Problem model

### Actors

- **omp extension**: observes one omp runtime session, owns the session-local state fold, and best-effort pushes JSONL messages over a Unix stream. The current POC opens one connection per extension process; the documented transport permits multiple sessions to be multiplexed, so the production contract must remain connection-independent.
- **agentgrid omp adapter**: owns the Unix listener, accepts multiple extension connections, validates relay records, converts complete relay snapshots into provider-neutral `SessionEvent::Snapshot`/`Gone`, reports adapter health, and isolates malformed or dead clients.
- **dashboard core**: owns the shared current snapshot store, project grouping, liveness/presentation reclassification, and rendering. It must not see omp wire data.
- **operator**: needs omp sessions grouped by canonical project and visible with the same attention, action, usage, title, prompt, file, and subagent metadata as other harnesses.

### Entities and state changes

- **Relay connection**: absent → connected → closed/reconnecting. Connection identity is transport provenance only, not session identity; one connection may carry one or several session ids depending on the extension contract.
- **Session incarnation**: a session id plus an explicit source incarnation/connection epoch if the protocol adds one; without that field, reuse after terminal retirement remains unresolved and cannot be made safe by adapter-local state alone.
- **omp session**: discovered by `session_hello`, updated by whole `snapshot` upserts and optional activity records, terminated only by scoped terminal evidence or an explicit observation policy. Native identity is `(HarnessKind("omp"), session_id)` plus incarnation when required.
- **Session relationship**: `parent_session` points from child to parent. Child admission may precede parent admission or observe a missing/reused parent; the adapter must preserve the identifier without inventing parent state.
- **SessionSnapshot**: complete provider-neutral state: canonical `ProjectId`, optional parent, `ObservationStatus`, `AttentionState` with liveness evidence, current/recent actions, metadata, usage, and timestamps.
- **Subagent relationship**: `parent_session` points from child to parent. The core currently stores `parent_id`; tree rendering is out of scope.
- **Adapter health**: listener bind/aliveness and ingress observations are separate from per-session freshness. Existing health reporters are Claude-specific, so an omp-specific health surface or deliberate reuse is a design decision.

### External promises

- The relay protocol is UTF-8 newline-delimited JSON over `/tmp/agentgrid-omp.sock`, overrideable by `AGENTGRID_OMP_SOCKET`; snapshots are emitted after state changes and every 5 seconds; the extension retries connection every 10 seconds.
- `session_hello` carries identity, cwd, title, model, parent, and creation time. `snapshot` is the primary full-state upsert and carries all `SessionSnapshot`-relevant fields.
- `session_bye` is an explicit terminal signal attempt, not yet verified as reliably delivered, ordered after the final snapshot, or authoritative across competing connections. A missing heartbeat is not an explicit terminal signal; it means observation may be unavailable/stale according to the agreed policy.
- The shared adapter contract accepts only complete `Snapshot` upserts or `Gone` tombstones and does not expose omp wire formats to core.
- Project identity is canonical git toplevel, otherwise canonicalized cwd, with an existing per-session cache and documented degraded fallback.
- `AttentionState` and `ObservationStatus` encode substantive state separately from freshness uncertainty; liveness evidence must be constructed by the adapter and not recomputed in presentation code.

### User-visible obligations

1. A running agentgrid instance can monitor multiple omp sessions concurrently.
2. Each valid session appears under the correct canonical project and harness tag.
3. Whole snapshots preserve current action/tool activity, attention kind, model/title, usage totals, prompts, final text, files, and parent id without leaking raw omp JSON.
4. Session completion removes the session exactly once only when terminal evidence is scoped to the correct incarnation; a disconnected client does not silently remain Current forever.
5. One malformed, oversized, slow, reconnecting, unauthorized, or misbehaving client cannot stop monitoring of other sessions or the dashboard; the local-socket threat model must be explicit.
6. Startup/bind failure degrades only omp monitoring and is visible through health/logging; existing harnesses continue.

### Constraints

- No disk state is added to agentgrid; the live server/extension remains the source of truth.
- stdout remains the JSON/TUI-owned protocol channel; adapter diagnostics go through existing logging/health paths.
- The first iteration uses the cooperative push integration; a file-scraping historical fallback is explicitly deferred.
- The POC extension currently swallows errors, guesses edit-path extraction, calls runtime title discovery only opportunistically, and has unverified approval/input/subagent/concurrent-session behavior. Those are design inputs, not accepted guarantees.
- The user requested planning/design only while another agent may be editing implementation; this work must not modify production code.

## Facts

| Statement | Status | How verified | Date |
|---|---|---|---|
| `HarnessAdapter` exports `kind()` and `run(sender)`; core receives only complete snapshots or `Gone`. | verified | Inspected `crates/dashboard/src/adapter.rs`. | 2026-09-21 |
| Harness identity is a string newtype; `HarnessKind("omp")` needs no core enum change. | verified | Inspected `crates/dashboard/src/snapshot.rs`. | 2026-09-21 |
| `SessionSnapshot` requires canonical project identity, observation status, attention/liveness, metadata, usage, bounded activity fields, and timestamps. | verified | Inspected `crates/dashboard/src/snapshot.rs:474-534`. | 2026-09-21 |
| Project identity resolution and per-session caching already exist and have a degraded uncanonicalized fallback. | verified | Inspected `crates/dashboard/src/project_identity.rs` and Claude design. | 2026-09-21 |
| The existing Claude adapter separates wire decode, pure state/mapping, listener, and runtime wiring; malformed input is category-only and isolated. | verified | Inspected `crates/dashboard/src/claude/DESIGN.md`, `wire.rs`, `listener.rs`, `mod.rs`. | 2026-09-21 |
| The protocol uses a Unix socket, JSONL, 5-second snapshots/heartbeats, 10-second extension reconnect, and `session_id` multiplexing. | verified | Inspected `dev/omp-extension/PROTOCOL.md:9-19`. | 2026-09-21 |
| The protocol snapshot contains all mapped fields and attention detail needed to build adapter-side liveness evidence. | verified | Inspected `dev/omp-extension/PROTOCOL.md:321-381,522-557`. | 2026-09-21 |
| Relay `session_bye` is emitted during extension shutdown; extension reconnect emits hello plus snapshot. | verified | Inspected protocol and `dev/omp-extension/agentgrid-relay.ts:312-385`. | 2026-09-21 |
| POC extension state is per extension process and accumulates usage, tools, files, prompts, and actions before emitting snapshots. | verified | Inspected `agentgrid-relay.ts:137-190,457-605`. | 2026-09-21 |
| Approval and interactive input payloads are not verified against live omp behavior; edit-path extraction is a guess; subagent behavior and concurrent sessions are not tested. | verified | Inspected handoff and protocol's unverified-events section. | 2026-09-21 |
| The correct freshness and terminal policy for a push session with no heartbeat is settled by existing core liveness rules. | unknown | Handoff proposes 15 seconds; current core contains lease/observation semantics that may make direct adapter expiry incorrect. Requires scenario/design decision. | 2026-09-21 |
| Omp health should reuse Claude's reporter or gain a separate typed reporter. | unknown | Existing `health.rs` exposes side-specific Claude/Opencode reporters; no omp surface exists. Requires design comparison. | 2026-09-21 |
| Extension distribution is an npm package, marketplace entry, or copied file. | unknown | Handoff explicitly defers the choice. Requires scope decision; it affects rollout, not snapshot mapping. | 2026-09-21 |
| `session_bye` is emitted during extension shutdown; reliable delivery/order and uniqueness are not established. | assumed | Inspected protocol and `agentgrid-relay.ts:377-385`; this proves attempted emission only, not transport delivery or authority. | 2026-09-21 |
| The POC creates one connection per extension process, while the protocol text permits multiplexing by session id. | verified | Compared `agentgrid-relay.ts:195-238` with `PROTOCOL.md:9-19`; production cardinality remains a compatibility decision. | 2026-09-21 |
| Relay timestamps have a stable source-clock, monotonic, or per-session ordering guarantee. | unknown | Protocol declares epoch milliseconds but no monotonicity, skew, sequence, or incarnation contract. | 2026-09-21 |
| A native session id is never reused across extension/runtime restarts. | unknown | No reuse guarantee was found in the protocol or POC. | 2026-09-21 |
| Local socket clients are trusted same-user peers and do not require authentication/authorization. | unknown | Socket path is documented; peer credential and directory-permission requirements were not specified. | 2026-09-21 |
| The existing core can express omp disconnect uncertainty without adapter-owned duplicate expiry. | verified | `snapshot::ObservationStatus::Unavailable` retains substantive state while marking current-turn uncertainty; the session-state design assigns transport observation, source reconciliation, and absence/tombstone eligibility to adapter-local code, while core owns latest snapshots, render-time liveness reclassification, and dismissal. | 2026-09-21 |
| One extension process maps to one session and never emits a second session id on its connection. | assumed | Current POC creates one state per extension invocation, but adapter contract/protocol says multiplexing is possible. Design must remain connection-independent. | 2026-09-21 |

## Open questions

| Question | Depends on it | Answer / date |
|---|---|---|
| Does the adapter publish an explicit `Gone` after heartbeat silence, or publish `Unavailable`/stale observation and let core decide retention? | Session lifecycle, resurrection prevention, and stale semantics. | Open — candidate comparison required. |
| What bounds are mandatory for lines, fields, connections, concurrent clients, and per-session state? | Fault isolation and memory/CPU safety. | Open — derive from protocol and Claude listener precedent. |
| Is malformed JSON/unknown message type dropped per line while the connection continues, or does the connection get closed? | Recovery vs abuse resistance. | Open — scenario envelope. |
| How are reconnects ordered against old connections and duplicate/out-of-order snapshots? | Snapshot monotonicity and stale resurrection. | Open — protocol has timestamps but no sequence number. |
| Does agentgrid need a distinct `NeedsKind::Question` mapping for omp interactive input, or does the first iteration only support permission? | Attention correctness. | Open — protocol currently only defines permission as `kind`; `user_input` is activity, not a wait classification. |
| Is a separate `OmpReporter` required for health UI semantics? | Runtime wiring and operator diagnostics. | Open — compare with a generic reporter vs extending `health.rs`. |
| Is relay protocol versioning added before shipping? | Compatibility and safe rejection of future records. | Open — current v0.3 label is document-only. |
| What is the supported extension distribution path for first release? | Rollout and user setup; not adapter core. | Open — explicitly deferred in handoff. |
| What happens when two live connections claim one session id, or an old connection sends `bye` after a new connection wins? | Identity/incarnation, terminality, and reconnect correctness. | Open — requires source incarnation/epoch rule. |
| Are hello, snapshot, and bye ordered/required, and may a connection switch session ids? | Decoder admission and connection membership. | Open — protocol contract must state this. |
| What are the line, field, collection, client, session, tombstone, and output-channel bounds? | Memory/CPU isolation and backpressure. | Open — choose explicit limits before implementation. |
| What is the local socket trust model and required path/peer authorization? | Session spoofing and endpoint safety. | Open — define whether same-user trust is sufficient. |
| Can child admission precede parent, and how are parent-id reuse/collision cases handled? | Subagent identity correctness. | Open — scenario policy. |
| What does graceful/abrupt agentgrid shutdown do to live clients and socket ownership? | Cleanup and reconnect behavior. | Open — runtime lifecycle scenario. |
| Does the first release permit a relay protocol change and coordinated mixed-version rollout? | Candidate B versus protocol-augmented Candidate D. | Open — user/product scope decision. |
| If Candidate D is chosen, is a fencing generation monotonic across incarnations, or is `(session_id, incarnation_id)` the durable identity? | Collision, old-bye, and ID-reuse safety. | Open — protocol rule must be explicit. |
