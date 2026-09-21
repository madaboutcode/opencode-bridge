# Agentgrid JSON State Stream — Requirements

Source: user discussion and advisor review, 2026-09-18
Status: COMPLETE

## Purpose

Add a supported public `agentgrid --json` mode. Its first consumer is testing
and debugging; future clients may use the same stream to build an alternative
grid UI.

The stream represents the same classified dashboard state as the TUI. It is not
a dump of raw OpenCode events or internal Rust structures.

## CLI and transport

- R1: `agentgrid --json` starts the JSON state stream instead of ratatui.
- R2: stdout contains newline-delimited JSON records only.
- R3: Diagnostics and human-readable logs go to stderr.
- R4: Each record is flushed so test/debug clients can consume it live.
- R5: The stream runs until SIGINT or SIGTERM.
- R6: The interface is a supported public contract with explicit schema
  versioning.

## Record lifecycle

- R7: Successful startup emits one complete snapshot, including when there are
  zero sessions.
- R8: Fatal startup/pairing failure emits one structured `error` record and
  exits nonzero.
- R9: An unrecoverable runtime failure emits one structured `error` record when
  stdout remains writable, then exits nonzero.
- R10: Runtime source degradation is represented in snapshot health, not as an
  error record.
- R11: Graceful SIGINT/SIGTERM emits one `shutdown` record and exits zero.
- R12: Abrupt termination may end without a shutdown record.

## Common record envelope

- R13: Every record contains:
  - `schema_version`, initially `1`;
  - `type`, one of `snapshot`, `error`, or `shutdown`;
  - a monotonically increasing `sequence`, starting at `1`;
  - `emitted_at`, an ISO-8601 UTC timestamp;
  - `agentgrid_version`.
- R14: Consumers must ignore unknown fields.
- R15: Breaking field, type, or semantic changes increment `schema_version`.
- R16: No schema negotiation, replay, resume token, or delta protocol is
  required in version 1.

## Snapshot contents

- R17: A snapshot is a complete state, not a delta.
- R18: `window` reports the active-window duration; the default is 900 seconds
  (15 minutes).
- R19: `inventory.projects` contains every project known to the process.
- R20: `inventory.sessions` contains every discovered session, including hidden,
  idle, and subagent sessions.
- R21: Each inventory session exposes stable opaque identity fields, source,
  project/parent relationships, generated display name, source activity time or
  null, activity age or null, lifecycle, and public classification.
- R22: Session classification exposes the result used by the TUI, including
  visibility and the relevant state (`running`, `needs_you`, `idle`, `stale`, or
  `unknown` for an unavailable current-turn observation whose evidence is still
  inside the active window), plus
  aggregate-compatible booleans where useful to clients.
- R23: Recent terminal sessions may be visible but are never classified as
  `running`.
- R24: `layout.projects` preserves the TUI's logical project order and generated
  project names.
- R25: Each layout project preserves the TUI's top-level session order and
  generated session names.
- R26: Layout entries include nested visible subagents in TUI display order.
- R27: Hidden inventory records remain available in `inventory` but are absent
- R28: `inventory.counts` describes all discovered records, including a distinct
  `unknown` count for unavailable current-turn observations that are still
  inside the active window. Its states are
  computed after the same active-window reclassification used by the TUI; its
  population includes nested subagent records.
- R29: `layout.counts` uses the same state and active-window semantics as the
  TUI, including live, idle, running, needs-attention, and unknown counts. Its
  population is the top-level rendered tile set, so its totals may differ from
  `inventory.counts` when subagent children are present (R47).

**2026-09-19 amendment (invariant-rebuild-completion T13c):** The public
classification and aggregate counts add `unknown` for a session whose
current-turn observation is unavailable. This preserves truthful, visibly
degraded state in `--json` rather than resolving unavailable evidence into
`running` or ordinary `idle`; per R15, the implementation schema version is
now `2`.

**2026-09-20 amendment (invariant-rebuild-completion T13):** OpenCode health
derives `sse_reconnecting` from the reconnect transport flag alone. The
transitional `sweep_only` state and `sweep_age_secs`/`sweep_at` fields are
removed because the demoted checker never writes sweep freshness; per R15,
the implementation schema version is now `3`.

**2026-09-22 amendment (invariant-rebuild-completion T21):** The `unknown`
classification, and both `unknown` counts, are bounded by the active window.
An unavailable current-turn observation is `unknown` only while its evidence is
inside `W`; at and outside `W` the same observation is classified `idle`,
hidden and counted idle, by exactly the same shared reclassification that
produces the TUI's states (R41) — so `inventory` classification, `layout`
entries and both count folds move together. This changes no field, type or
value set: the state names, the counts and the schema shape are unchanged, and
`visibility` keeps its non-`idle` definition, so R15's *breaking*-change
qualifier does not apply and `schema_version` stays `3`. The narrower meaning
of `unknown` is recorded here and in `docs/specs/dashboard/visuals.md` R6.10;
the run's delivery profile carries the approved amendment, its accepted
false-negative risk and its reversal trigger.
- R30: Snapshot health includes derived OpenCode and Claude state plus nullable
  latest-observation timestamps and ages. OpenCode exposes the latest SSE frame
  age; it has no sweep-freshness state or sweep-age fields.
- R31: The public schema excludes prompts, transcript bodies, tool payloads,
  raw upstream events, token/quota details, absolute project paths, geometry,
  coordinates, colors, and internal lease fields in version 1.

## Emission semantics

- R32: The stream emits an initial snapshot after initial classification.
- R33: It emits another snapshot when public semantic state changes, including:
  - inventory membership or public session/project fields;
  - classification or window visibility;
  - layout grouping, ordering, or generated names;
  - aggregate counts;
  - derived health status.
- R34: A session crossing the active-window boundary triggers a snapshot.
- R35: A window change triggers a snapshot.
- R36: The 250ms TUI redraw interval alone does not trigger a snapshot.
- R37: A timestamp/age counter changing while classification and health remain
  unchanged does not trigger a snapshot.
- R38: Multiple changes handled in one event-loop turn may be coalesced into one
  complete snapshot.
- R39: `emitted_at` and sampled age fields do not participate in change
  comparison.

## Implementation boundaries

- R40: Define dedicated public JSON DTOs; do not serialize `SessionSnapshot`,
  `AttentionState`, `LivenessBasis`, or other internal types directly.
- R41: Reuse the existing active-window classification and TUI semantic
  grouping/order logic rather than implementing a second classifier.
- R42: Add a JSON output sink beside the existing TUI sink.
- R43: Keep stdout ownership, startup error mapping, and graceful shutdown at
  the CLI boundary.
- R44: Do not add HTTP/WebSocket/socket daemon APIs, bidirectional control, or a
  general UI framework as part of version 1.

## Acceptance criteria

- R45: `agentgrid --json` produces valid NDJSON and never writes non-JSON data
  to stdout.
- R46: A consumer can determine, from one snapshot, all discovered sessions,
  which ones the default 15-minute TUI would show, their TUI layout order, and
  current aggregate counts.
- R47: The historical-session regression can be tested by comparing the
  inventory session age/classification with its layout visibility; the
  inventory and layout counts use the same post-window definitions while
  retaining their distinct populations.
- R48: A second client can render the TUI's logical project/session layout from
  the snapshot without knowing Rust types or OpenCode wire format.
- R49: Startup failure, runtime degradation, graceful shutdown, schema version,
  and sequence behavior are covered by tests.
- R50: Existing TUI behavior and terminal mode remain unchanged when `--json` is
  not supplied.

## Open Questions

None blocking the version-1 task. The advisor resolved remaining defaults in
favor of a complete, versioned, state-change stream for testing/debugging first.

## Next Step

→ software-design and writing-implementation-plans, then implementation.
