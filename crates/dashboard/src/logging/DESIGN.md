# agentgrid debug logging

Built after Ajeesh saw an opencode session sitting at opencode's own
permission-required prompt while `agentgrid` showed the tile as plain
`Running`. Root cause (mapper.rs's `map_sse_kind` silently drops any
unmapped SSE event kind) is not fixed here — this module exists so the next
time that happens, it's a `grep`, not a source-reading investigation.

## Two tiers

**Tier A — always on, no env var to enable, bounded/rotating.** One record
per raw frame/payload ingested at either entry point (opencode SSE frame in
`opencode/mod.rs::handle_sse_frame`, Claude hook JSON in
`claude/hook.rs::parse_hook_input`), plus one record when the mapper's
`map_sse_kind` hits its `_ => return None` arm (the highest-value line in
this whole change), plus one record at each `SessionRegistry::apply` /
`registry.apply` call site. Every Tier A record carries: `event_id`, source
(`opencode`/`claude`), session id, event kind string, RFC3339 timestamp,
payload byte size, and key names only (never values) — see "Redaction"
below. Written to `agentgrid.log`.

**Standing rule: every early return in the interpretation path emits a drop
record naming the guard.** The first version of this module only made the
mapper's *unmapped-kind* drop observable (`map_sse_kind`'s `_ => return
None` arm). A later review of the opencode permission-detection incident
found the same silent-drop shape one level up: `map_sse_fragment`'s own
early-return guards (missing `session_id`, missing/negative `seq`, invalid
id, session-id mismatch, an unknown or stale/duplicate sequence, and a
quarantined route) dropped a frame with no trace at all — worse than
"unmapped", since kind-based interpretation never even ran. `log_dropped_
frame(guard, kind)` closes this generally: any early-return guard in the
interpretation path that would otherwise silently drop a frame calls it,
naming the guard as a fixed, short identifier (never a payload value). This
is a standing rule for future guards in this path, not a one-off fix scoped
to the guards named above.

**Tier B — opt-in, `DASHBOARD_LOG_RAW=1`.** Additionally writes the
*entire* raw payload (full SSE frame JSON, or full Claude hook JSON) to a
separate file, `agentgrid-raw.log`. Applies identically to both sources —
opencode tool payloads carry file contents just like Claude's; there is no
"lower-sensitivity" source. The raw file's first line, written once when
this process is the one that creates the file, is a banner: `# agentgrid
raw capture — may contain file contents, paths, or secrets from tool
payloads. Local debugging only. Do not share this file.`

## Redaction policy (Tier A)

Key names only, never values — top-level keys, plus, for each top-level
field whose value is itself a JSON object, that field's own keys. Recursion
never goes past this one level (`redact.rs::summarize_payload_keys`).

**Dynamic-key guard:** if an object's own key count exceeds 20
(`redact::MAX_KEYS_BEFORE_ELISION`), its keys are not logged — they may be
data (env var names, file paths, header names), not structure — only the
count, marked `keys_elided_count=<n>`. This check applies independently at
the top level and at each nested object; an elided top level skips nested
traversal entirely (there is no reliable field name to recurse into).

## Retention

Both tiers: 10 MiB per file (`MAX_LOG_FILE_BYTES`), 3 files total
(`MAX_LOG_FILES` — the live file plus two rolled generations:
`agentgrid.log` -> `.1` -> `.2`, oldest dropped). Location:
`~/.local/state/agentgrid/`, override via `DASHBOARD_LOG_DIR`.

## Correlation

`next_event_id()` mints one id per ingested raw frame/payload; a `tracing`
span opened at ingress carries `event_id`/`source`/`session_id` and is
entered around the whole per-frame pipeline, so every nested log call for
that frame — the mapper decision, the state-machine transition — inherits
the same fields automatically without an id parameter threaded through
business-logic signatures.

## Sync-write tradeoff

Writes are synchronous (`writer.rs`, no `tracing-appender`, no background
writer thread) so a panic or abnormal exit can never lose buffered lines;
the accepted cost is that a write happens inside the same task that
processed the event, so a slow/contended disk under Tier B raw capture
could measurably stall event processing — i.e. the debug tooling could
perturb the exact behavior being debugged. Accepted, not accidental; not
architected around.

## Failure handling

Any I/O error on any write — full disk, permission denied, path
unavailable — is swallowed silently and permanently disables further writes
on that writer for the rest of the process's life (`writer.rs`). No retry,
no panic, no propagated error into event processing.

## Out of scope

- Metrics, timing histograms.
- Spans-as-distributed-traces, or any tracing backend beyond a local file.
- A log viewer UI.
- Fixing the actual opencode permission-detection gap (`mapper.rs`'s
  unmapped-kind arm) — this module only makes the drop observable.

Do not grow this into an observability platform by accretion — a new need
here is a new decision, not an extension of this file's scope.
