# Agentgrid E2E Certification — Model

## Problem model

The certification target is the observable chain, not an adapter in isolation:

```text
controlled OpenCode/Claude stimulus
  -> REST/SSE/hooks
  -> production adapter
  -> canonical session state
  -> active-window classification
  -> production TUI in a real PTY
  -> shutdown and resource cleanup
```

### Actors

- **Certification runner** owns temporary directories, ports, sockets, child
  processes, PTYs, schedules, timeouts, and evidence artifacts.
- **OpenCode service** supplies REST inventory and SSE lifecycle events.
- **Claude CLI/hooks** supply real hook events when Claude support is advertised.
- **Agentgrid** is the system under test. The runner launches the production
  binary, not a test-only application path.
- **Independent oracle** records literal stimuli and calculates expected
  activity, lifecycle, metadata, and visibility without importing production
  adapter or reducer code.
- **PTY observer** captures screen text and process/terminal outcomes. It is an
  observation channel, not the semantic oracle.

### Entities and state changes

- **Session**: identity, metadata, lifecycle, attention, parent/child relation,
  source activity time, presence freshness, and optional bounded heartbeat lease.
- **Raw event/observation**: literal wire payload, source identity/sequence,
  receipt time, and provenance.
- **Publication**: the production snapshot presented to the shell.
- **Evidence bundle**: PTY transcript/screenshots, independent inventory,
  stimulus log, expected ledger, process logs, exit statuses, and cleanup
  report.

The key invariant is that metadata, reconcile receipt, and heartbeat do not
invent semantic activity. A heartbeat may preserve presence only while a
previously evidenced, bounded lease is valid. A historical session must remain
outside `W` after repeated metadata-only observations.

### External promises

- OpenCode exposes the supported REST/SSE wire protocol and session timestamps.
- Claude exposes the supported hook invocation protocol when enabled.
- The PTY exposes what a user can actually see and interact with.
- The operating system reports process, socket, port, and terminal cleanup.

These promises are compatibility claims and require a pinned real-harness lane;
they cannot be established by a protocol fixture alone.

### User-visible guarantees

- Default `W` is 15 minutes.
- Fresh, stale, terminal, running, permission, and subagent states are shown
  consistently with the source ledger.
- Old sessions are not counted as live or rendered as actionable merely because
  they were listed or had metadata refreshed.
- REST/SSE or hook failure is visible and recovery does not require an
  unadvertised dashboard restart.
- Normal quit and abnormal termination restore the terminal and remove owned
  resources.

### Constraints

- Never modify the user's real Claude settings, OpenCode database, sessions,
  sockets, ports, or credentials.
- Use observable synchronization barriers, not arbitrary sleeps.
- Keep the deterministic fixture independent from production mapping, folding,
  timestamp, and classification helpers.
- No advertised integration may be silently skipped. Results are `PASS`,
  `FAIL`, `BLOCKED`, `UNSUPPORTED`, or `FLAKY`.
- Preserve the current historical-session failure before implementing a fix.

## Facts

| Statement | Status | How verified | Date |
|---|---|---|---|
| The default dashboard window is 15 minutes. | verified | Inspected `docs/specs/dashboard/overview.md` and `shell/window.rs`. | 2026-09-18 |
| Listing/reconcile receipt is not intended to refresh activity. | verified | Inspected dashboard specs and metadata design. | 2026-09-18 |
| Current production behavior can count multi-hour sessions as live in the 15-minute view. | verified | Real local OpenCode inventory plus fixed-size PTY reproduction: 124 live, cards 191h–300h old. | 2026-09-18 |
| Metadata observations can update the freshness used by active-window reclassification. | verified | Traced `opencode/mapper.rs` → canonical freshness → publication → `shell/reclassify.rs`. | 2026-09-18 |
| No checked-in app-level certification runner currently exists. | verified | Repository inspection; existing tools are partial hook capture/manual smoke harnesses. | 2026-09-18 |
| The production binary can be built and launched against a local OpenCode service. | verified | `cargo build -p dashboard --bin agentgrid` and isolated tmux run. | 2026-09-18 |
| A real Claude hook path is available when the opt-in integration is enabled. | verified | Inspected `dev/hook-capture/` and Claude support specifications. | 2026-09-18 |
| The exact pinned OpenCode/Claude compatibility versions and CI credentials are fixed. | unknown | Release configuration has not yet been chosen. | 2026-09-18 |
| The preferred cadence for the slow lease-expiry scenario is fixed. | unknown | PR versus release/nightly placement is a release-policy choice. | 2026-09-18 |

## Open questions

| Question | Depends on it | Answer / date |
|---|---|---|
| Is Claude a release-advertised integration for this certification milestone? | Whether the real Claude lane is release-blocking. | If advertised, its pinned lane is required; otherwise it is explicitly out of scope. |
| Which supported upstream versions and credentials are pinned? | Real-lane reproducibility and CI setup. | User/release configuration required. |
| Does the slow bounded lease test run on every PR or only the release lane? | CI duration, not correctness. | Recommended: seeded-old fast path on PR; full wall-clock expiry in release/nightly lane. |
