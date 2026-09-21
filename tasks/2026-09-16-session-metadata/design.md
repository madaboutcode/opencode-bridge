# SessionMetadataUpdated — session title, model, and token usage

Status: design agreed (2026-09-16), not yet implemented.
Branch: `feat/liveness-lease`.

## Goal

Dashboard tiles currently cannot show what model a session is running, how many
tokens it has used, or — for top-level Claude sessions — any real title at all.
This adds all three, for both harnesses, as one harness-neutral fact.

Who uses it: a single local developer watching their own sessions in the
`agentgrid` TUI. Display-only. Not billing, not metering, not an audit trail.

## The model

One new canonical event kind, named for what changed about the session — not for
where the information came from:

```rust
CanonicalEventKind::SessionMetadataUpdated {
    title: ObservedField<String>,
    model: ObservedField<String>,
    usage: ObservedField<Usage>,
}

pub struct Usage {
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cache_read_tokens: u64,
    pub cache_creation_tokens: u64,
}
```

`ObservedField<T>` (`Keep` / `Set(T)` / `Clear`) already exists in
`session_state/events.rs` and already carries the required semantics: `Keep`
means "this observation established no fact", which is distinct from `Clear`
("proven absent"). One event rather than three because a single observation
almost always learns several of these facts at once.

Both adapters emit this same event. Nothing outside an adapter knows whether the
facts came from a file, a hook, or a REST response.

| Fact | Claude learns it from | opencode learns it from |
|---|---|---|
| title | transcript `ai-title` line (parent) / `agent-<id>.meta.json` `description` (subagent) | `SessionInfo.title` (already fetched) |
| model | `message.model` in the transcript | agent/model info |
| usage | fold over transcript assistant lines | `SessionInfo.tokens` (already fetched, currently untyped `Value`) |

`PostModelSwitch` was dropped from the model row (2026-09-16): the
transcript already carries `message.model` on every assistant line, so the
hook is redundant as a source and widening the allowlist for it is not
worth doing. This table's Claude-side reads depend on `transcript_path`
crossing the hook boundary and the adapter being allowed to open it —
authorized narrowly by `docs/specs/dashboard/claude.md` R14/R17 (amended
2026-09-16 for exactly this). Do not build against this table without that
amendment; it is not a separate, later-arriving permission.

## Rules (non-negotiable — each exists because of a specific failure)

1. **Never touches `Phase` or `AttentionState`.** Enforce structurally: the
   reducer arm for this kind may only write the metadata fields. Hooks/SSE remain
   the sole authority for lifecycle and attention. Two sources of truth for
   attention, arriving at different latencies, produce flickering tiles.

2. **Liveness-neutral. Must not renew a session's activity lease.** Today
   `SessionMachine::apply` renews `last_activity_at` unconditionally. A
   transcript re-read after a file rewrite would otherwise hand a *dead* session a
   full `MAX_LIFETIME` extension off stale bytes — in the exact branch that exists
   to stop tiles showing `Running` for hours. Narrow the renewal so it fires only
   for `EventCause::ExternalEvent`, or for an `ExternalObservation` that produced a
   semantic change. Check first that no existing test asserts unconditional
   renewal for `ExternalObservation`; opencode observations that change state
   still renew, so the property should hold.

3. **Token totals are folded per `message.id`, never summed per line.** Claude
   Code writes one assistant message as several transcript lines (one per content
   block), each stamped with the *whole* API call's usage. Measured on the 12
   largest real transcripts on this machine: naive per-line summing inflates
   totals by 1.65x–2.67x. Keying a map by `message.id` and summing its values also
   makes a re-read-from-zero idempotent by construction — same keys, same values,
   same total — so resync needs no dedup check.

4. **Subagent metadata must be emitted while the subagent is alive.** The
   original failure this work came from: the model fact on
   `PostToolUse(Agent).resolvedModel` arrives ~19ms *after* `SubagentStop` has
   already tombstoned the child session, so it lands on a session that no longer
   exists. The child's own transcript carries its model on its first line, so emit
   at/after `SubagentStart`. Never emit this at stop.

5. **A parent's usage includes its children's.** Subagents are tombstoned when
   they finish and their tiles disappear. If each session reported only its own
   tokens, a parent that spawned ten subagents burning 500k tokens would show
   almost nothing, because the sessions that spent it are gone. Parent usage =
   own fold + last-known totals of its children, retained past each child's
   tombstone. A live child's own tile still shows only its own usage. This is the
   only place the parent/child relation enters, and it is confined to how the
   Claude adapter computes the number.

## Out of scope

- **Cost in dollars.** `cost-state` reports `totalCostUSD: 0` / `modelUsage: {}`
  throughout on this account (subscription billing, not per-token). A cost tile
  would read $0.00 forever. Do not build it.
- **Per-turn attribution** ("this turn used N tokens"). Session-level only. The
  `tool_use_id` correlation that would enable per-turn precision is available
  (hook `tool_use_id` matches the transcript's `message.content[].id` exactly —
  verified) but is not required for session-level facts and is not being built.
- **Walking `parentUuid` chains.** Not needed once facts are session-level.

## Verified facts this design rests on

All confirmed live against Claude Code CLI 2.1.270 during the design spike;
re-verify rather than trust if something looks wrong.

- `SubagentStart` carries `agent_id` and the **parent's** `transcript_path`. It
  does **not** carry `agent_transcript_path` — that appears only on
  `SubagentStop`, which is too late (see rule 4). The child's path must be
  derived: `<dirname(parent transcript_path)>/<parent session_id>/subagents/agent-<agent_id>.jsonl`.
  Verified against two concurrently running subagents, bound correctly by content.
- Sidecar `agent-<agent_id>.meta.json` carries `agentType`, `description`,
  `name`, `toolUseId`, `spawnDepth`.
- Transcript lines are typed by a top-level `type` field. Only `assistant`
  (carries `message.model`, `message.usage`, `message.id`) and `ai-title`
  (carries `aiTitle`) matter here. `ai-title` is re-emitted many times per
  session as the title evolves — last one wins. Subagent transcripts have no
  `ai-title`.
- Transcript files are append-only in normal operation (inode stable, size
  monotonic across 8 checkpoints). Compaction was **unverified** at design time
  and is now measured (2026-09-16, on a real twice-compacted transcript):
  compaction **appends** and never rewrites. It writes one
  `isCompactSummary` line of `type: "user"` — a type the decoder already
  ignores — and continues in the same file; all 108 pre-compaction assistant
  messages were still present in a file that had since grown to 2631 lines and
  6.8 MB. No `message.id` spanned a compaction boundary, so compaction never
  re-emits and cannot double-count. Rule 3's resync requirement therefore
  defends against external replace/truncate, not against compaction; it is
  still required and still tested synthetically, since nothing guarantees a
  transcript is only ever rewritten by Claude Code.
  That same file independently reconfirms rule 3 on data this design never
  examined: 630 assistant lines over 303 distinct `message.id`s — 2.08x
  inflation if summed per line, inside the 1.65x–2.67x range measured in the
  spike.
- Top-level Claude sessions currently set no `wire_title` at all; only subagents
  do (`agent_type`). Parents fall back to a generated nickname.
- opencode's `SessionInfo` already carries `title`, `cost: f64`, and
  `tokens: Value` on every response the adapter already fetches.

## Placement

All Claude-specific reading lives inside `crates/dashboard/src/claude/`. The file
reading is private wiring — the same status as the hook listener parsing stdin
JSON — not a concept anything outside the adapter names or sees. `mapper.rs`'s
existing `DOES NOT: Parse transcripts` contract line and `mod.rs`'s "never reads
transcripts" line both need updating; do not silently violate them.

Keep the two mechanisms separable and separately testable:
- reading forward over an append-only file, detecting rewrite (inode change or
  size regression) and re-reading from zero — testable against arbitrary bytes,
  with no JSON or session concepts involved;
- decoding one line into facts — a pure function over bytes.

## Acceptance criteria

1. A top-level Claude session's tile shows its real title from `ai-title` instead
   of a generated nickname.
2. A subagent's tile shows a title from its sidecar (`description`, falling back
   to `name`, then `agentType`) and shows its model while it is still running.
3. Token totals are correct — specifically, they match a `message.id`-keyed fold
   and are *not* inflated by the multi-line-per-message duplication.
4. Rewriting a transcript underneath a running dashboard (truncate / replace with
   a shorter file / swap the inode) recovers correct totals rather than producing
   garbage or a permanently stuck reading. Tested synthetically.
5. A session whose transcript grows does **not** have its liveness lease renewed
   by that growth alone.
6. No metadata path can alter `Phase` or `AttentionState`.
7. opencode emits the same event from data it already receives.
8. `make build && make test && make clippy && make fmt` all pass. Every new
   GUARANTEE has a test; CONTRACT blocks and `DESIGN.md` updated in the same
   change, per the project's conventions.

## Phases

- **P1** — shared: the event kind, the `Usage` type, the reducer arm, the
  snapshot fields, the liveness narrowing (rule 2).
- **P2** — Claude: file reading, decoding, the per-`message.id` fold, subagent
  path derivation and sidecar titles, rollup (rule 5), emission wiring.
- **P3** — opencode: type `SessionInfo.tokens`, emit the same event.

P3 is small and proves the event is genuinely harness-neutral. If it turns out
not to be small, stop and report rather than expanding scope.
