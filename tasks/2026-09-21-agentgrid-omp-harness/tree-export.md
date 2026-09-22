- 2026-09-21-agentgrid-omp-harness scenarios
  - ROOT: An agentgrid process monitors omp sessions through cooperative Unix-socket relay [type:condition]
    guards: agentgrid may be absent; omp extension may be absent, disconnected, restarted, or incompatible.
    invariant: core sees only complete provider-neutral snapshots or explicit tombstones; one session identity never aliases another.
    - Startup and endpoint ownership [type:event]
      guards: agentgrid starts and creates the configured socket path.
      - path absent and bind succeeds
        - listener owns the socket; omp clients can connect; omp health reports available after accept loop starts.
      - stale Unix socket exists
        - replace only an owned/stale socket safely; never delete a regular file, symlink, or competing live socket.
      - path is regular file, symlink, permission-denied, or bind races
        - omp monitoring degrades visibly/category-only; opencode/Claude and dashboard continue.
      - a competing agentgrid/adapter endpoint is live
        - one owner fails safely; clients must not be silently split or data merged.
    - Attach and identity correlation [type:condition]
      guards: a connection sends hello/snapshot records.
      - valid hello with new root session
        - admit `(omp, native session_id)` once, resolve/cached project identity, publish complete snapshot.
      - valid child session with parent_session
        - preserve parent_id under same harness; do not require tree UI or infer missing parent.
      - two roots in one project
        - retain two distinct session ids and snapshots; project grouping is shared only by ProjectId.
      - same native id on a new connection/reconnect
        - update the same session only if freshness/order policy accepts it; never duplicate or alias.
      - hello missing/invalid identity, cwd, timestamp, or required fields
        - reject category-only; no partial admission or fabricated identity.
    - Steady-state delivery [type:event]
      guards: admitted session receives snapshot and optional event records.
      - valid full snapshot
        - map all fields, construct adapter-owned liveness evidence, publish one upsert.
      - duplicate or out-of-order snapshot
        - deterministic ordering rule prevents old data from overwriting newer state; if no safe ordering fact exists, preserve uncertainty rather than infer.
      - unknown record type or extra fields
        - decide forward-compatibility policy; unknown semantics must not mutate state.
      - valid JSONL record is oversized, truncated, unterminated, or invalid UTF-8
        - bounded parser drops record/connection according to policy; later clients continue.
      - one client sends a slow stream or floods records
        - bounded read/concurrency/resource policy contains it; other sessions remain observable.
    - Connection loss and recovery [type:event]
      guards: extension retry behavior and socket listener lifecycle.
      - graceful session_bye
        - emit exactly one Gone for that session; late records cannot resurrect retired identity without explicit new-session rule.
      - abrupt disconnect before bye
        - mark observation unavailable or stale after defined freshness bound; do not claim completion; reconnect can resync full snapshot.
      - reconnect sends hello then snapshot
        - resync existing identity without duplicate tile; establish new connection membership without trusting connection identity.
      - old connection sends late snapshot after reconnect
        - use session/freshness/epoch policy to reject stale data deterministically.
      - agentgrid listener restarts while omp continues
        - clients reconnect; current session state reappears from hello/snapshot; no historical replay promised.
    - Lifecycle and attention semantics [type:condition]
      guards: relay reports running, idle, permission wait, and user input.
      - running snapshot with turn/tool evidence
        - publish Running with correct turn/liveness basis.
      - idle snapshot after completion
        - publish Idle with source timestamp; do not infer completion from silence.
      - approval requested/resolved
        - if verified and mapped, permission attention enters/exits deterministically; otherwise unsupported payload is isolated and documented.
      - interactive user input
        - update last prompt/activity; do not infer NeedsYou question unless protocol explicitly provides that fact.
      - snapshot heartbeat absent beyond freshness bound
        - classify unavailable/stale according to one owner; never silently retain Current forever.
    - Subagents and shutdown [type:event]
      guards: omp can create separate session files/processes; parent_session is protocol metadata.
      - child sends independent hello/snapshots
        - admit child as separate omp session with parent_id; parent usage/attention is not fabricated from child unless protocol says so.
      - child or parent ends first
        - child tombstone and parent state remain independently correct; no cascading Gone without evidence.
      - session_shutdown sends bye
        - terminal snapshot/tombstone is emitted once and timers/connection are cleaned up.
      - process crashes or is killed
        - no bye; freshness/reconnect path handles uncertainty and recovery.
    - Compatibility and rollout [type:decision]
      guards: protocol is labeled v0.3 but messages currently show no version field/negotiation.
      - same known protocol shape
        - decode and map under explicit bounds.
      - future/older shape differs
        - reject safely or negotiate; never silently reinterpret fields.
      - extension not installed, not loaded, or distribution updated
        - dashboard remains functional for other harnesses; omp absence is visible and install path is documented outside adapter core.
    - Design-space baseline and axes [type:decision]
      guards: choose only after scenarios establish required authority and failure behavior.
      - minimal POC-shaped push adapter
        - simplest path; risks connection/lifecycle/order ambiguity and weak bounds.
      - adapter-owned normalized state machine
        - stronger deterministic lifecycle/order semantics; more code and policy ownership.
      - core-owned generic observation/reconciliation layer
        - centralizes lifecycle/freshness; risks widening core with harness-specific trust/transport semantics.
      - pull/file fallback instead of cooperative push
        - no extension dependency but loses real-time richness and is explicitly deferred for first iteration.
