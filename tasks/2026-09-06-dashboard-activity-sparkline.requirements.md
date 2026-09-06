# Dashboard activity sparkline — Requirements

Source: grill-me session, 2026-09-06
Status: COMPLETE

Builds on the hybrid session block in `tasks/2026-09-06-dashboard-ux-redesign.design.md` ("Chosen direction").

## Purpose

- R1: Every session block shows a small rolling graph of recent activity. Its job is to answer, for a running session, "is this session actually doing things, or has it stalled?" For waiting and idle sessions it shows activity fading to zero.

## What counts as activity

- R2: One unit of activity is one change to the session's snapshot as received by the shell, with `last_updated` excluded from the comparison. (The OpenCode reconcile sweep re-emits unchanged sessions every 60s with a fresh timestamp; those must not count.)
  - R2.1: Both harnesses use the same rule. No adapter changes.
  - R2.2: Known consequence, accepted: a Claude session thinking or writing a long reply draws flat, because hook events only arrive at tool boundaries.
- R3: A session's graph counts its own changes plus its children's (subagents whose `parent_id` is this session). A parent shown Running only because of a running child (R6 in the command-center requirements) must not read as stalled.
- R4: Subagent rows do not get a graph of their own.

## Window and scale

- R5: The graph covers the last 4 minutes in 12 buckets of 20 seconds. Fixed width of 12 cells in every tile.
- R6: Buckets advance on the redraw tick, not only when a change arrives, so the line keeps rolling and fades on its own.
- R7: Fixed scale, identical across all sessions: one glyph step per change, full height (█) at 7 or more changes in a bucket. No per-session normalisation. (Design note: 0 is ▁, 1..7 are ▂▃▄▅▆▇█, so zero and one never share a glyph and differ by more than colour.)
- R8: A bucket with zero changes draws as ▁ so the baseline stays visible. A session with no recorded history shows 12 baseline cells.
- R9: History starts when the dashboard starts. Nothing is seeded from the harnesses; a busy session looks flat for its first minutes after launch. Accepted.

## Placement and appearance

- R10: The graph sits on the handle row (the `├ <nickname>` row), right-aligned, directly under the title row's state block.
- R11: If the handle row cannot fit nickname, two spaces, and the 12-cell graph, the graph is omitted for that block. Never truncated.
- R12: Colour: non-zero bars in TEXT_SECONDARY (same as the nickname), zero baseline in TEXT_DIM. No state colour, no accent on selection.
- R13: Uses the eight Unicode block glyphs ▁▂▃▄▅▆▇█ in both Nerd and Plain icon modes.

## Open Questions

- none

## Next Step

→ software-design (small: a per-session ring of 12 bucket counts kept in the shell, keyed by session id, fed from `App::apply_events`; render in the session block's handle row)
