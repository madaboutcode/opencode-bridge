# Dashboard UX redesign

Status: DIRECTION CHOSEN (see "Chosen direction" and "Handoff" at the end). Hybrid is now the only render path (v1 and the `--ui` flag are gone, launch is plain `cargo run -p dashboard`); see "Handoff" for what landed on 2026-09-06 and what is still open. Masonry layout kept. Everything drawn on it is
reconsidered. Inputs: two live screenshots (2026-09-06), the element
inventory in `tmp/ux-audit/inventory.md`, the fact table in
`tmp/ux-audit/facts.md`, `visuals.md`, `layout.md` R5.1-R5.3, and
`tasks/2026-09-06-dashboard-command-center-ux.requirements.md` (R0-R16).

## The one question

**"Which session needs me next, and what does it want?"**

Every element below either helps answer that or is gone.

## What is wrong today (from the screenshots)

1. **Whole tiles are painted in state color.** With 31 questions open the
   screen is a wall of pink. Urgency painted everywhere is urgency nowhere.
2. **Age is ignored by the visuals.** `question · 240h` gets the same
   weight as `question · 12s`. A ten-day-old question is not a question,
   it is a dead session.
3. **Random project colors compete with state colors.** Six saturated badge
   hues carry no meaning and pull the eye harder than the state glyphs.
4. **Two names per tile, wrong one first.** The random nickname is bold
   and first. The wire title, which says what the session is doing, is dim
   and last.
5. **Raw markdown in the body.** `**NIT**`, backticks, `**Next:**`.
6. **Empty tiles.** With three sessions, each gets a third of the screen
   and nine tenths of it is blank. Area follows urgency weight, not
   content.
7. **Rows spent on chrome.** A separate `⋯` row, a `files:` row, a bottom
   `+N sessions  +N idle` row, a per-project session count that repeats
   the header.
8. **Footer is a key cheat-sheet.** Ten bindings on the one row that
   should show window state. A second, dead footer underneath disagrees
   with it.
9. **No harness or model shown.** The user cannot tell which tool to
   switch to.
10. **Running does not move** in Nerd mode. The only animation is in plain
    mode.

## Principles

- **Color means state, nothing else.** Surfaces are neutral. Identity
  (project, session, harness) is text at different weights.
- **State color touches at most three things per tile:** a one-column left
  stripe, the state glyph, the state word. Never a background.
- **Age drives emphasis.** Fresh is bold. Stale is normal. Decayed is gone
  from the grid (requirements R5).
- **Every number appears once.** Header holds global counts. Region row
  holds per-project counts. Nothing repeats.
- **Only Running moves.**
- **Area follows content.** A tile never grows past what it has to say.

## Surfaces and text (Tokyo Night, unchanged hues)

| Token | Hex | Use |
|---|---|---|
| `GUTTER` | `#16161e` | screen background |
| `PLATE` | `#1a1b26` | project region |
| `TILE` | `#1f2335` | every session tile, all states |
| `TILE_SELECTED` | `#292e42` | selected tile surface |
| `TEXT_PRIMARY` | `#c0caf5` | titles, current action, body when fresh |
| `TEXT_SECONDARY` | `#a9b1d6` | handle, harness tag, body when aging |
| `TEXT_DIM` | `#565f89` | counts, recent actions, `you:` context, idle |

Removed: `TILE_BG_QUESTION`, `TILE_BG_NEEDS_YOU`, `TILE_BG_RUNNING`,
`TILE_BG_IDLE`, `LIVE`, `PROJECT_COLORS` (all six), `STATUS_IDLE` as a
distinct color (idle is `TEXT_DIM`, and that is now intentional, not a
collision).

## State system

| State | Color | Glyph (Nerd / plain) | Motion | Decays |
|---|---|---|---|---|
| Blocked | `#f7768e` | `■` filled square, both modes | none | never |
| Waiting | `#e0af68` | `●` both modes | none | to idle after window |
| Running | `#7aa2f7` | quadrant spinner `◐◓◑◒`, both modes | 250 ms/frame, one revolution per second | n/a |
| Idle | `TEXT_DIM` | `○` | none | n/a |

"Waiting" is the user-facing word for the model's NeedsYou. "Blocked" is
the new fourth variant (requirements R1-R2). Failures render as Waiting
(R7). Blocked shares its hue with today's question color because it is
the only state that earns red: a human must act or nothing proceeds.

Glyph choice deliberately drops the Font Awesome circles. Three geometric
marks (`■ ● ○`) plus a spinner read at any size, need no font, and cannot
be confused with the harness icons. Nerd-only glyphs remain for the
harness tag and the action verbs.

**Emphasis by age.** Same color, different weight:

| Age since state change | Glyph and state word | Body text |
|---|---|---|
| under 5 min | bold | `TEXT_PRIMARY` |
| 5 min to window | normal | `TEXT_SECONDARY` |
| Blocked, any age | bold | `TEXT_PRIMARY` |

**Age format.** `12s`, `4m`, `2h`, `3d`. Never `240h`.

## Header

```
 ⌂ sessions   14 projects · 163 sessions              ● 7 need you   ⠹ 3 running
```

- Brand text is no longer `opencode`. The dashboard watches more than one
  harness. `sessions` is a placeholder; see Open items.
- One combined "need you" count, Blocked plus Waiting (R12), in amber. If
  any Blocked exists, the glyph is `■` in red and the count stays amber.
  That one glyph is the only thing on screen that goes red at a distance.
- Idle count leaves the header. It lives in the footer window line.
- The running spinner in the header shares the tile frame, so the whole
  screen pulses in step.

## Project region

```
 opencode-mcp                                       ■ 1  ● 2  ⠹ 3   +22
```

- Name in `TEXT_PRIMARY` bold. No badge, no background, no accent color.
- Per-state counts right-aligned in state colors, only for states present.
- `+22` in `TEXT_DIM` is every session not tiled (idle and overflow). It
  replaces the bottom row, freeing one row per region.
- The bare session count (`28`) is gone. Header has the total, this row
  has the breakdown.

Region separation is the plate against the gutter plus this row. The
screenshot shows this already works without the colored badge.

**2026-09-06 (later):** the identity dot before the project name is
dropped from the frame's title border. The name itself already carried
the identity hue, bold ("Chosen direction"'s "Color by status, with
restraint"); the dot next to it was a second glyph doing the same job.
Now the name is the only identity-colored element in the row — every
signal shown once.

## Tile

One neutral surface. One-column stripe at the left edge in state color.
Row 1 carries the state glyph, the title, and the harness tag right-aligned.

**Extended regime, Waiting:**

```
▌● Reset local D1 DB and rerun migrations               claude
▌  Heimdall · waiting 4m · opus
▌
▌  …The working directory shifted branches mid-
▌  investigation. Let me clarify which branch the
▌  running app is actually on before I reproduce.
▌
▌  ↳ ⠹ Frigg  ✎ layout.rs
▌  ↳ ● Thor
▌  you: reproduce the login bug on staging
```

**Extended regime, Running:**

```
▌⠹ Fix push notification token refresh                opencode
▌  Njord · running 6m
▌  ✎ NotificationManager.swift
▌  ⌕ didRegister
▌  ▸ AppDelegate.swift
▌  $ swift build
```

**Extended regime, Blocked:**

```
▌■ tear down staging                                     claude
▌  Rorschach · blocked 12s · opus
▌
▌  $ terraform destroy -auto-approve
▌  wants permission to run
```

Row by row:

| Row | Content | Style | Notes |
|---|---|---|---|
| title | state glyph, then wire title; nickname if no wire title | glyph in state color, title `TEXT_PRIMARY` bold | Claude has no wire title today (facts table), so Claude tiles show the nickname here until the adapter supplies one |
| harness | right end of the title row: `claude` / `opencode` | `TEXT_SECONDARY` | R11: prominent, text label. Dropped when inner width is under 30 so it never eats the title (prototype showed `Prot… claude` at 18 columns). Nerd glyph per harness to be verified in-terminal, see Open items |
| handle | `nickname · state age · model` | nickname `TEXT_SECONDARY`, state word in state color, age and model `TEXT_DIM` | model only when the snapshot has one (Claude today, OpenCode none) |
| body | last assistant text, markdown stripped, tail-kept | per age table | the `⋯` row is gone; a leading `…` on the first kept line marks the cut |
| action | current action as verb glyph + basename | `TEXT_PRIMARY` | see verb glyphs |
| recent | previous actions, newest first | `TEXT_DIM` | elastic block for Running |
| subagent | `↳` glyph nickname action | connector `TEXT_DIM`, glyph in the subagent's state color, rest `TEXT_SECONDARY` | up to 3, then one summary line |
| you | `you: ` last user prompt | `TEXT_DIM` | lowest priority, elastic tail for Waiting and Blocked |
| blocked detail | the tool call awaiting permission | `TEXT_PRIMARY` | Blocked only. Claude's wire carries `tool_name` and `tool_input` on PermissionRequest and `elicitation_request` on Elicitation (`claude/hook.rs:298-312`); the snapshot has to grow a `detail` field to carry it |

Removed from the tile: the `files:` row (recent actions already show the
files), the inverted question badge, the state-colored background, the
`⋯` row.

**2026-09-06 (later), "body recedes, ask comes forward":** within the
elastic body block (Waiting's final-assistant-text block; the same rule
also covers Needs-you's own elastic block and, in kind, Idle's), the
*last* paragraph — the run of non-blank lines after the final blank line,
or the whole text when there's no blank line — renders `TEXT_PRIMARY`.
Every earlier paragraph stays `TEXT_DIM`. Idle's last paragraph would be
`TEXT_SECONDARY` (idle is already de-emphasized overall), but this isn't
reachable yet: `block.rs`'s `Bucket` enum still collapses
Question/NeedsYou/Idle into one `Waiting` render path (see its own module
doc), so there's no code path today that shows Idle with this rule
applied distinctly. The `you:` block and Running's action/recent rows are
unchanged by this rule.

**Verb glyphs for actions** (one cell, then a space, then the basename or
the command):

| Verb | Nerd | Plain |
|---|---|---|
| edit / write | U+F044 pencil | `✎` |
| read | U+F02D book | `▸` |
| search / grep | U+F002 magnifier | `⌕` |
| shell | U+F120 terminal | `$` |
| fetch / web | U+F0AC globe | `⇣` |
| other tool | U+F013 gear | `·` |

Codepoints are candidates and must be verified in the user's terminal
before they ship, per the palette's existing rule.

**Compact regime, h 3 to 4:**

```
▌● Reset local D1 DB and rerun migrations
▌  Heimdall · waiting 4m
▌  …which branch the running app is actually on.
```

**Narrow, wi 6 to 11:**

```
▌● 4m
▌Heimdall
```

**Minimal, wi 3 to 5:** stripe and glyph only. Below that: stripe only.
The stripe is the color-only regime `layout.md` R5.3 already calls for.

**Selection:** tile surface becomes `TILE_SELECTED`. Nothing else changes.
Reverse video is removed. The `enter select` hint is removed until Enter
does something.

**2026-09-06 (later):** this section's own "One-column stripe at the left
edge in state color" line, above, was never built until now — the render
path went straight from `layout.md`'s inset column to "Chosen
direction"'s tree-connector rows without a stripe. Built as originally
specified here: every session block draws `▌` in the plate's own left
inset column (`layout.md` R5.3, `wi = outer − 2`), full tile height, in
`STATUS_NEEDS_YOU` (Waiting) or `STATUS_RUNNING` (Running); omitted below
`wi = 3`, where the color-only regime already paints the whole cell.
Selection now owns this stripe instead of "Chosen direction"'s orange
tree connectors and orange title: a selected tile's stripe turns
`ACCENT`, full height, and that plus the `▸` before the harness icon are
the only orange left anywhere in the tile — the tree connectors go back
to `TEXT_DIM` and the title keeps its normal state/primary color, even
when selected.

## Area follows content

`layout.md` R5.2 gives tiles area by urgency weight only. That is why
three sessions fill the screen with blank. New rule:

- A tile's height is capped at its extended-regime demand: title, handle,
  body up to 6 rows, actions up to 4, subagents up to 3, `you` up to 2,
  plus blank separators. Width is capped at 72 inner columns.
- Squarify still packs by weight, then each tile shrinks to its cap and
  the surplus stays as plate. Tiles do not move to fill the gap.
- Region height is capped the same way: tag row plus the tallest tile.

With three sessions this gives three short cards across the top and quiet
plate below, which is honest. With sixty it changes nothing, because
demand exceeds allocation and the ladder does what it does now.

This is the one change that touches `layout.rs` rather than just
rendering. It needs its own spike.

## Footer

```
 window 15m · 3 live · 160 idle · 4 projects hidden                             ? help
```

- Keys leave the footer. `?` opens the existing help panel, which already
  lists them.
- `window all` when show-all is on.
- Hidden projects are a count, not a name list. The names are in help, or
  come back when the window widens.
- The dead mosaic footer is deleted.

## Text hygiene

- Strip markdown before wrapping: `**`, `` ` ``, leading `#`, list markers
  to `·`. Collapse blank lines. Lives in `text.rs`, applies to body,
  title, `you:`.
- Action text shows basenames, never full paths. `mkdir -p /Users/…` was
  half a tile.

## Motion

One animation, one job: the Running spinner says "this is happening now."
It is the quadrant sequence `◐◓◑◒` at 250 ms, the tick the app already
has. The braille sequence was tried in the prototype and reads as dust at
one cell; the quadrant glyph has the same footprint as `●` and `■`, so the
three state marks share one visual weight. It
appears in the tile glyph, the subagent glyph, the region count, and the
header count, all on the same frame. Blocked does not blink. Nothing
fades. Nothing slides.

**2026-09-06 reversal:** actors move, tallies don't. A subagent row is an
actor (it's a session in its own right), so a Running subagent now spins
on the same tick as its parent tile's title-row state block, not the
static mark. The header's `N running` count and the frame border's
running count stay static — they're tallies of actors, not actors
themselves.

## What the model has to grow (requirements R0)

| Need | Field | Claude source | OpenCode source |
|---|---|---|---|
| Blocked state | `AttentionState::Blocked { since, detail }` | PermissionRequest, Elicitation, attention Notification | none, never emits Blocked |
| Model name | `SessionSnapshot::model: Option<String>` | `SessionStart.model`, parsed and discarded today (`claude/state.rs:205`) | `AgentInfo.model` from the agent catalog endpoint, which the dashboard never calls today (`opencode.rs:182`, `:607`) |
| Wire title for Claude | existing `wire_title` | none on the wire; open | already present |
| Subagent name | `SessionSnapshot::agent_label: Option<String>` | `agent_type`, on six event types, never read (`claude/hook.rs:274-346`) | `AgentInfo.name` via the same catalog call |
| Blocked detail | `Blocked { detail }` | `tool_name` + `tool_input`, or `elicitation_request` | never Blocked |
| Files for Claude | existing `files_touched` | `Edit`/`Write` `file_path` is already extracted for the action line but never accumulated (`claude/action_line.rs:93`) | already present |
| Parent Running while child runs | derived in reclassify (R6) | n/a | n/a |

The asymmetry to design around: OpenCode has no structural blocked signal
and never will show Blocked. Claude has no wire title, files, cost, or
tokens. Every row above degrades to "not shown" when a harness lacks it.
Nothing on the tile is a fixed slot that goes empty.

## Open items

1. **Brand word in the header.** `sessions`? `fleet`? The binary is
   `dashboard`. Your call.
2. **Harness glyphs.** Text labels work alone. If you want an icon, pick
   from Nerd Font in your terminal: Claude has no dedicated glyph.
3. **Claude wire title.** The hook stream has no session title. Options:
   first user prompt truncated to one line, or nothing and rely on the
   nickname. I recommend the first prompt.
4. **Codepoint verification** for the six verb glyphs, in your terminal.
5. **Project hue.** I removed it entirely. If fourteen unnamed regions
   feel too uniform in practice, the fallback is one dim hue on the
   region name only, never on a badge. Decide after seeing the spike.

## Spike plan

1. Palette and glyph changes, stripe, neutral surfaces, header, region
   row, footer. Rendering only, no model change. Compare in a real
   terminal against the two screenshots above.
2. Tile ladder rewrite to the row table above, markdown strip, basename
   actions, age format.
3. Area cap in `layout.rs`.
4. Model growth: Blocked, model, agent label, R6 parent Running.
5. Update `visuals.md` R6.x and `layout.md` R5.2 to match what shipped.

## Chosen direction (2026-09-06, after two prototype rounds)

Prototypes: `tmp/20260906-prototype-dashboard-tui/index.html` (round 1,
state-signal variants) and `round2.html` (round 2, three visual
languages: Frames, Ledger, Glyph). The user picked a hybrid: **Glyph's
layout with Frames' colors and Frames' subagent styling.** This
supersedes the "Tile" section above where they differ.

**Surfaces.** One flat background, `GUTTER` `#16161e`, everywhere. No
plate fill, no tile fill. `PLATE`, `TILE`, `TILE_SELECTED` are unused.

**Project frame.** Rounded box in `TEXT_DIM`, name in the top border with
an identity dot before it:

```
╭─ ● opencode-mcp ─────────────────────── ■ 1  ● 2  ⠹ 3 · +22 ─╮
│                                                              │
╰──────────────────────────────────────────────────────────────╯
```

Identity dot hues, cycled by project, never used for state: purple
`#bb9af7`, green `#9ece6a`, teal `#73daca`, magenta `#ff79c6`. Per-state
counts in the border are glyph plus number in the state color. `+N` is
untiled sessions in `TEXT_DIM`.

**Session block.** Icon gutter and tree connectors. Title left, state
block right-aligned. Rows after the title hang off `├` and `└` in
`TEXT_DIM`:

```
 󰚩 Tear down staging                          ■ blocked 12s
 ├ 󰅩 Rorschach · opus
 ├  terraform destroy -auto-approve
 └  wants permission to run

  Fix push notification token refresh        ⠹ running 6m
 ├ 󰅩 Njord
 ├  NotificationManager.swift
 ├  didRegister
 ├  AppDelegate.swift
 ├ ● reviewer
 └ ⠹ tester   xcodebuild test
```

- Title row: harness icon in `TEXT_SECONDARY`, title `TEXT_PRIMARY`
  bold, state glyph + word + age right-aligned in the state color. Bold
  when fresh (under 5 min) or blocked. **2026-09-06:** a lowercase
  harness-name text tag (`claude`/`opencode`) rides beside the icon,
  same `TEXT_SECONDARY` style, at 40 or more inner columns — the glyph
  alone can't tell the two harnesses apart, and in Plain mode (no
  OpenCode glyph) the tag is the only harness marker there is. From 30
  up to 39 columns the icon (if the harness has one) stands alone, same
  as before; below 30, neither shows.
- Handle row: nickname `TEXT_SECONDARY`, `· model` `TEXT_DIM` when known.
- Body rows: assistant text (waiting), tool detail (blocked), current
  action then recent actions (running). Action rows carry the verb icon
  in `TEXT_SECONDARY`; current action `TEXT_PRIMARY`, recent `TEXT_DIM`.
- Subagent rows, Frames styling: the state glyph in its state color
  replaces the row icon, then the name in `TEXT_SECONDARY`, then the
  action with its verb icon. Running subagents spin.
- One blank row between sessions inside a frame.
- Session blocks occupy the tile rects the existing squarify pass
  already produces, so a wide frame still gets side-by-side blocks.

**State colors** as before: blocked `#f7768e`, waiting `#e0af68`, running
`#7aa2f7`. The braille spinner `⠋⠙⠹⠸⠼⠴⠦⠧⠇⠏` at 250 ms animates only in a
session's own title-row state block. Every other running mark is static:
header count, frame count, subagent rows use `▶` (Nerd U+F04B) in the
running color. Counts are counts, not activity; the quadrant glyph decision above is reversed, because
the prototype's HTML rendering made braille look thinner than a real
terminal does.

**2026-09-06:** subagent rows moved off the static mark. A Running
subagent is an actor, not a tally entry, so it now uses the animated
braille spinner on the same tick as its parent tile's title-row state
block. `▶`/U+F04B stays only on the header count and frame count.

**Selection.** Accent orange `#ff9e64`. The selected session's tree
connectors and title turn orange and a `▸` precedes its harness icon.
Reverse video is removed.

**Header.** `↪ sessions` brand in orange, counts `TEXT_DIM`, right side
`● 7 need you   ⠹ 3 running` (the need-you glyph is `■` in red when any
session is blocked).

**Footer.** Key bar: ` j/k move   ] window   a all   ? help   q quit ` with
key letters in orange and words in `TEXT_SECONDARY`, then right-aligned
`window 15m · 7 live · 2 idle · 1 project hidden` in `TEXT_DIM`.

**Harness glyphs.** Claude is `❊` (U+274A, eight teardrop-spoked
propeller asterisk), plain Unicode, both icon modes. OpenCode is Nerd
U+E795, no icon in Plain mode. Decided by the user 2026-09-06.

**Title fallback.** Title row shows `wire_title`. When a harness has no
wire title (Claude today), fall back to the last user prompt, first line,
markdown stripped, truncated. Only if that is also empty, the nickname.
The nickname always stays on the handle row.

**Color by status, with restraint.** Three more places carry color, each
with one meaning:
- Project name in the frame border takes its identity hue, same as its
  dot, so a project is findable by color as well as by name.
- Title text takes the state color for waiting and blocked sessions (the
  ones that need you). Running and idle titles stay `TEXT_PRIMARY`.
- Handle-row nickname takes `TEXT_SECONDARY` always. Tree connectors stay
  `TEXT_DIM` always. Nothing else gains color.

**Sizing.** A session's tile area must not depend on its subagents: not
their count, not their state. Weight is the session's own state only.
Confirmed rule; if the layout is found doing otherwise, that is a bug.

**Narrow blocks.** Below 30 inner columns the harness label is dropped
and the state block shows glyph + age only. Below 12, glyph + age on the
title row, nickname below. **2026-09-06:** the harness-name text tag
beside the icon is back at 40 inner columns and up; from 30 to 39 the
icon alone stands (as this section already said); below 30, still
nothing.

## Later ideas (from an Empryo agent-TUI screenshot, 2026-09-06)

Not in the spike. Take when the model grows:

- **Action rollup with failures.** One row at the top of a running block,
  `80 actions · 1 edit · 3 failed`, failures in red, then only the last few
  actions. Claude sends `PostToolUseFailure` today and the adapter drops it
  (facts table). Gives failures a home without a new urgency tier (R7).
- **Done mark per action row.** A `✓` column for finished actions, spinner
  for the one in flight. Works in plain mode; color alone does not.
- **Per-action duration, right-aligned.** Needs adapters to timestamp each
  action. Not in the snapshot today.
- **Absolute time past 24 h.** `Sep 4` instead of `240h`.

Leave: cost/token line (overview.md R10 says non-goal), task panels,
steering queue, stop button, context bar. Those need to own the session;
a hook-watching dashboard does not.

## Handoff (2026-09-06, end of session)

**State of the spike.** A coder agent is building the v2 render path
per the brief: new module `crates/dashboard/src/mosaic/v2/`, additive
constants in `palette.rs` (ACCENT, identity hues, braille frames), flag
`--ui=v2` / `DASHBOARD_UI=v2` in `main.rs` and `shell/app.rs`, and the
same flag on `examples/mosaic_dump.rs`. Scope excludes: Blocked state,
model name, area cap, any change to snapshot/adapters/layout/reclassify
or the v1 path. Evidence asked for: build, test, clippy clean; text
dumps to `tmp/ux-audit/v2-*.txt`; the exact live launch command.

**Spike result (01:40).** Coder reported done: build, 384 tests, clippy
clean. Launch: `cargo run -p dashboard -- --ui=v2`. Files:
`src/mosaic/v2/{mod,frame,block}.rs`, additive edits to `palette.rs`,
`mosaic/mod.rs`, `main.rs`, `shell/app.rs`, `examples/mosaic_dump.rs`.
Dumps in `crates/dashboard/renders/v2-*.txt`. Coder's judgment calls:
Question and NeedsYou both render as "waiting"; recent actions shown
newest first; the aggregate-chip and summary-region frames have no
render evidence (no fixture exercises them); Plain icon mode is
untested by the dump.

**Gate findings from the dump, sent back to the coder as fixes.** (1)
Title row has no harness icon and no leading space; the title starts at
inner column 0. (2) Adjacent frames share a border column (`││`) with no
gap. (3) `1 projects hidden` pluralization. If the coder did not get to
these before the session closed, they are the first thing to do.

**Check before trusting it.** Read the v2 dump for the design-center
scenario against the mockups in "Chosen direction": frame title border
with identity dot and glyph+count, title row with right-aligned state
block, `├`/`└` hanging rows, subagent rows with the sub's state glyph,
key-bar footer, braille spinner. Then run the live binary with the flag
against real sessions and look at it in a real terminal. Verify the Nerd
codepoints (harness U+F0F0/U+E795, verbs U+F044 U+F02D U+F002 U+F120
U+F0AC U+F013) render in that terminal, not just in the browser.

**Pre-existing dirt.** Every file in `git status` under `crates/dashboard`
except `palette.rs` and `mosaic/mod.rs` (and whatever v2 adds) was already
modified before this session, from the 2026-09-05 Claude hook work.
`renders/design-center-150x42.txt` was rewritten at 00:33 by running the
dump example; its diff shows v1 output already differs from the checked-in
golden. Sort that out before committing anything.

**Open bug: streaming turn shows "waiting".** Read-only trace done
(agent `status`, no edits). No live capture was taken because the only
Claude socket is the production one and the OpenCode server needs its
per-instance password. Three candidate causes, none confirmed:

1. Claude listener ordering (`claude/listener.rs:229-258`): each hook is
   its own connection and its own spawned task, so a late `Stop` or
   `Notification(idle_prompt)` from the previous turn can land after the
   new turn's `UserPromptSubmit` and set NeedsYou, with nothing to clear
   it during a tool-free streaming reply. Plausible for `idle_prompt`;
   less so for `Stop`, which finishes seconds before a human can type.
2. OpenCode `is_running` (`opencode/reconcile.rs:42-49`) trusts the
   server's `time.idle` / `time.updated` / `outcome`. Between
   `session.execution.started` and the terminal event, no SSE case
   refreshes on text streaming, so a 60 s sweep that reads "idle" from
   the server mid-reply would flip the tile. Needs one `curl
   /api/session` mid-stream to confirm or kill.
3. R6 not implemented: a parent session whose turn ended while its
   subagents are still working legitimately gets `Stop` and shows
   waiting, even though work is visibly happening. If the observation was
   made on a session running subagents, this is the cause and the fix is
   R6 (parent shows Running while any child runs), already planned.

To confirm: run `examples/claude_snapshot_tap.rs` on a scratch socket
with a scratch settings file (its doc comment explains), submit a prompt
in a session with no tools and one with subagents, and read the
AttentionState sequence. Fix only what the capture shows.

**Landed later on 2026-09-06 (second half of the session).**

- v1 render path, ladder, footer module, `--ui` flag and `UiMode` deleted;
  v2 folded up into `src/mosaic/` (`block.rs`, `frame.rs`, `report.rs`,
  `text.rs`). Every inline test module in mosaic/, shell/, claude/,
  naming/, opencode/ now lives in a sibling `<name>_tests.rs`.
- R6 implemented in `shell/reclassify.rs`: a parent whose child is
  displayed Running (after the window pass) shows Running with the
  earliest child `turn_started`. Hypotheses 1 and 2 above remain
  unconfirmed and untouched.
- Title fallback (wire_title → first line of last prompt → nickname),
  waiting titles in amber, project name in identity hue, Claude glyph
  `❊` U+274A in both icon modes, one bare `│` spacer row between action
  rows and subagent rows.
- Subagent-driven tile sizing: cause was `tile_weight()` adding +1 per
  subagent; already fixed in the working tree, now pinned by
  `zero_vs_three_running_subagents_produce_identical_tile_rects`.
- Activity sparkline on every handle row
  (`tasks/2026-09-06-dashboard-activity-sparkline.{requirements,design}.md`):
  `shell/activity.rs` ring, change detection in `App::apply_events`,
  parent folds children, 12 cells × 20 s, grey, dropped when narrow.
- Quota band above the key bar reading OpenQuota's SQLite cache
  (`tasks/2026-09-06-dashboard-quota-band.design.md`): `src/quota/`
  reader + 30 s poller, and `src/mosaic/quota_band.rs` renderer both
  landed; `renders/design-center-150x42.txt` shows the two-row band.
- Not yet verified live in a real terminal. First thing next session:
  `cargo run -p dashboard` and look at colours, spinner, sparkline
  motion, and the band against the mockups.
- Agent incidents worth knowing: `examples/claude_snapshot_tap.rs` was
  deleted by an agent and restored from the session transcript (verify
  it still matches what its author expects); a brief `git stash` on
  `renders/` was reverted. All 61 dirty entries are still uncommitted,
  including the 2026-09-05 work that predates this redesign; sort that
  into commits before anything else lands.

**Next steps, in order.**

1. Review the spike live. Fix what the terminal shows differently from
   the HTML prototype. Decide the header brand word.
2. Model growth: `Blocked { since, detail }`, `model`, `agent_label`,
   Claude `files_touched`, R6 parent-Running. Then the Blocked block and
   the handle-row model text in v2.
3. Area cap in `layout.rs`.
4. Action rollup, done marks, absolute ages (section above).
5. Rewrite `docs/specs/dashboard/visuals.md` R6.x and `layout.md` R5.2 to
   match the hybrid (v1 and the flag are already gone). Add spec entries
   for the sparkline and the quota band.
6. Quota band open items: Fable/monthly scoped limits as a third bar;
   a real label for the second Codex account.

**Artifacts.** Prototypes and screenshots in
`tmp/20260906-prototype-dashboard-tui/` (`index.html` round 1,
`round2.html` round 2, PNGs). Audit material in `tmp/ux-audit/`
(`inventory.md`, `facts.md`, v1 renders). Requirements in
`tasks/2026-09-06-dashboard-command-center-ux.requirements.md`.
