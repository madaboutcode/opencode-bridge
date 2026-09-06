# Dashboard visual inventory

Paths are relative to `/Users/ajeesh/projects/madaboutcode/opencode-mcp/crates/dashboard/src/`.

Two draw passes compose one frame. `mosaic::draw` paints header, body, and its own footer. Then `shell::app::App::render` overpaints the footer row and toggles reverse-video on the selected tile.

## 1. Screen regions

| Region | Rect | What it draws | File:line |
|---|---|---|---|
| Whole screen background | full area | solid `GUTTER` fill, no border anywhere in the app | `mosaic/render.rs:122` |
| Header | row 0, full width, height 1 | see header table below | `mosaic/render.rs:137`, `544-617` |
| Body | rows 1..h-2 | `GUTTER` fill, then project regions | `mosaic/render.rs:149`, `156` |
| Footer (mosaic version) | last row | `q quit  arrows/jk move  enter select  ] window  a all` in `TEXT_DIM`, right-aligned `hidden:`/`aggregated:` text | `mosaic/render.rs:619-670` |
| Footer (shell version, wins) | last row, cleared to `GUTTER` first | full line in `TEXT_PRIMARY`, truncated with `…` | `shell/footer.rs:68-88` |
| Help overlay | replaces entire screen | see overlay table | `shell/help.rs:34-65` |
| "terminal too small" | centered single line, `TEXT_PRIMARY` | only thing drawn below 40x12 | `mosaic/render.rs:673-688` |
| Empty state | centered single line in body, `TEXT_PRIMARY` | `No sessions updated in last {W}m — {N} older sessions hidden — press ] or a` | `mosaic/render.rs:693-710` |

**Header contents**, left to right, separated by a raw ` · ` span with default color (`mosaic/render.rs:556-613`):

| Segment | Text | Style | Condition |
|---|---|---|---|
| Brand | ` {header_glyph} opencode ` | `STATUS_RUNNING`, BOLD | always |
| Counts | `{P} projects · {S} sessions` if width >= 100, else `{S} sessions` | `TEXT_DIM` | always |
| Question | `{glyph} {n}` | `STATUS_QUESTION`, BOLD | n > 0 |
| Needs-you | `{glyph} {n}` | `STATUS_NEEDS_YOU`, BOLD | n > 0 |
| Running | `{spinner} {n}` | `STATUS_RUNNING`, BOLD | n > 0 |
| Idle | `{glyph} {n}` | `TEXT_DIM`, BOLD | n > 0 |

Counts come from all projects, including ones folded into the aggregate chip (`mosaic/render.rs:514-534`).

**Footer text actually shown** is built at `shell/footer.rs:30-64`:
`window: {W}m|all ({live} live / {idle} idle)  q quit  j/k/arrows move  ][ window  w reset  a all  ? help`, then optionally `  hidden: {name} ({n} idle), …` and `  aggregated: {P} projects ({S} sessions)`.

**Help overlay** (`shell/help.rs:17-64`): `GUTTER` full-screen wash, then a centered `PLATE` panel 48 wide by `rows+2`, inset 1 cell on each side. Title `opencode dashboard — key bindings` in `TEXT_PRIMARY`, blank line, then ten rows of key padded to 15 columns in `STATUS_RUNNING` plus description in `TEXT_SECONDARY`, blank line, `press ? / q / Esc to close` in `TEXT_DIM`. No border.

## 2. Region chrome inside the body

Each project region draws a `PLATE` background (`mosaic/render.rs:243`), no border, then a tag row and optionally a bottom row.

| Element | Content | Style | File:line |
|---|---|---|---|
| Project badge | ` {name} ` truncated to width minus count | `GUTTER` on `project_color(idx)` background, BOLD | `mosaic/render.rs:295-304` |
| Session count | ` {n}` | `TEXT_DIM`, BOLD | `mosaic/render.rs:306-314` |
| Per-state counts | `{glyph} {n}` segments joined by two spaces, right-aligned; drawn only if region width >= 24 and it fits | each in its own `STATUS_*` color, BOLD | `mosaic/render.rs:317-384` |
| Bottom row | `+{n} sessions` then `+{n} idle`, joined by two spaces | `TEXT_DIM` | `mosaic/render.rs:393-429` |
| Aggregate chip | `PLATE` fill plus `+{P} projects ({S} sessions)` | `TEXT_DIM`, BOLD | `mosaic/render.rs:487-512` |

Project accent color is used for the badge background only, never plates, tiles, or borders (`mosaic/palette.rs:84-90`).

## 3. Tile anatomy

Every tile fills its plate with `tile_bg(state)` (`mosaic/render.rs:455`), then writes lines starting at `plate.x + 1` with inner width `wi = plate.width - 2` (`mosaic/render.rs:459-470`). There is no border and no left gutter glyph column.

The regime is picked purely by inner width and height (`mosaic/ladder.rs:1051-1087`):

| Condition | Regime | Rows drawn |
|---|---|---|
| `h == 0` or `wi == 0` | degenerate | nothing |
| `wi < 3` | tiny | nothing |
| `wi <= 5` | narrow | glyph; then age if `h >= 2` |
| `wi <= 11` | medium | `{glyph} {age}`; then nick if `h >= 2` |
| `wi >= 12, h == 1` | wide-h1 | `{glyph} {nick} · {age}` |
| `wi >= 12, h == 2` | wide-h2 | nick row, status row |
| `wi >= 12, h == 3..4` | compact | nick, content, status, optional subagent |
| `wi >= 12, h >= 5` | extended | per-state block stack below |

### Row-by-row, extended regime

| Row | Source field | Truncation | Color | Glyph | File:line |
|---|---|---|---|---|---|
| nick | `SessionView.nick` | ellipsis to `wi - 2` | `tile_text(state)`, BOLD, plus DIM when idle | `state_glyph(state, tick)` then space | `mosaic/ladder.rs:243-255` |
| status | state plus `age` | short form below width 16 | see status table | none | `mosaic/ladder.rs:362-432` |
| action | `current_action` | word-wrap capped at 2 rows | `tile_body(state)` | none | `mosaic/ladder.rs:637-641` |
| subagent | `subs[]` | ellipsis to `wi - 2` | connector in `TEXT_DIM`, rest in `tile_text(sub.state)` | `connector_glyph()` then the subagent's own state glyph | `mosaic/ladder.rs:273-296` |
| title | `wire_title` | wrap capped at 2 rows | `TEXT_DIM`, except needs-you where it is `tile_body(NeedsYou)` | none | `mosaic/ladder.rs:652-659`, `808-815` |
| files | `files_touched` joined by `", "`, prefixed `files: ` | wrap capped at 2 rows | `TEXT_DIM` | none | `mosaic/ladder.rs:623-627`, `660-671` |
| assistant | `final_assistant_text` | tail-kept wrap, first kept row replaced by `⋯` | `tile_body(state)` for question and needs-you, `TEXT_DIM` for idle | none | `mosaic/ladder.rs:143-160`, `769-775` |
| you | `last_user_prompt`, prefixed `you: ` | wrap capped at 3 rows | `TEXT_DIM` | none | `mosaic/ladder.rs:734-743` |
| recent | `recent_actions` | consecutive duplicates collapse to `text ×N`; tail-kept to budget | last two rows `TEXT_SECONDARY`, earlier rows `TEXT_DIM` | none | `mosaic/ladder.rs:561-602` |

Block order and drop priority differ per state. Blocks marked with a blank prefix insert one empty row above themselves when they render (`mosaic/ladder.rs:604-618`).

| State | Block order | Elastic block | Drop order, first dropped first | File:line |
|---|---|---|---|---|
| Running | nick, action, status, subagent, title(blank), files(blank) | recent actions, appended last, no blank prefix | files, title, subagent | `mosaic/ladder.rs:620-701` |
| Question | nick, badge, assistant(blank), you(blank), title(blank), subagent | assistant text | subagent, title, you | `mosaic/ladder.rs:703-787` |
| NeedsYou | nick, title, status, subagent, assistant(blank), you(blank) | assistant text | you, subagent, status, title | `mosaic/ladder.rs:789-880` |
| Idle | nick, title, status, assistant(blank) | assistant text | status, title | `mosaic/ladder.rs:886-943`; unreachable, idle sessions never get a tile |

### Status line forms

| State | Wide form, `wi >= 16` | Narrow form | Style | File:line |
|---|---|---|---|---|
| Question | ` question · {age} ` | ` ? {age} ` | `GUTTER` text on `STATUS_QUESTION` background, BOLD — the only inverted badge on a tile | `mosaic/ladder.rs:369-384` |
| NeedsYou | `needs-you · {age}` | `need · {age}` | `STATUS_NEEDS_YOU` | `mosaic/ladder.rs:385-396` |
| Running | `running · {age}` | `run · {age}` | `STATUS_RUNNING` | `mosaic/ladder.rs:397-405` |
| Idle | `idle · {age}` | same | `STATUS_IDLE` | `mosaic/ladder.rs:406-410` |

When subagents exist but no subagent row rendered and at least 4 columns remain, a ` {connector}{count}` tail is appended in the most urgent subagent's state color, BOLD (`mosaic/ladder.rs:413-429`).

### Compact regime, h of 3 or 4

Rows are nick, one content line, status, and at `h == 4` with subagents present one subagent line showing nick plus `+{extra}` and no action text (`mosaic/ladder.rs:447-475`). The content line source depends on state: question uses the first line of the assistant text, running uses `current_action`, needs-you and idle use `wire_title` (`mosaic/ladder.rs:434-445`).

### Subagents

Idle subagents are dropped entirely before render (`mosaic/view.rs:246-259`). The rest sort most urgent first, question before needs-you before running, ties keep spawn order (`mosaic/view.rs:163-174`, `265`). Up to 3 render one line each with action text. Above 3 they collapse to one summary line, `{glyph} {nick} {action} · {N} others {waiting|running|idle}` (`mosaic/ladder.rs:302-357`).

### Age formatting

`{n}s` under a minute, `{n}m` under an hour, else `{n}h` (`mosaic/view.rs:85-94`). The timestamp basis is turn start for running, turn end for needs-you, last update for idle (`mosaic/view.rs:144-161`).

### Harness tag

Not drawn. `SessionId` carries a `harness` field (`snapshot.rs:58`), but nothing under `mosaic/` reads it. Only `tasks/2026-09-05-dashboard-harness-tag.plan.md` mentions it. The project tag is the region badge described above, not a per-tile element.

## 4. Tile sizing

Sizing is two nested squarify treemap passes in a height-doubled virtual space, so cells read as square (`mosaic/layout.rs:170-207`).

Weights are urgency only, never subagent count: needs-you and question weigh 3.0, running weighs 2.0, idle weighs 0.0 and is never tiled (`mosaic/layout.rs:69-70`, `234-240`). A project's region weight is the sum over its non-idle sessions (`mosaic/layout.rs:247-253`).

| Threshold | Constant | Effect | File:line |
|---|---|---|---|
| 40x12 | `VIEWPORT_MIN_W/H` | below this only "terminal too small" | `mosaic/layout.rs:43-44` |
| 14x7 raw | `REGION_MIN_W/H` | below this a region becomes `Summary`, tag row only, no tiles | `mosaic/layout.rs:41-42`, `361-365` |
| 7x2 raw | `SUMMARY_FLOOR_W/H` | below this the project folds into the aggregate chip | `mosaic/layout.rs:54-55`, `291-293` |
| 3 tiles | `MAX_TILES_PER_PROJECT` | extra sessions become `+N sessions` | `mosaic/layout.rs:58`, `412-413` |
| 12x5 | `TILE_MIN_W/H` | declared but not enforced in the layout path | `mosaic/layout.rs:39-40` |

Each region reserves row 0 for the tag and, when plate height is at least 3 and there is idle or overflow to report, the last row for the bottom row (`mosaic/layout.rs:415-434`). Tiles get the rows between. Every rect insets 1 column on the right and 1 row at the bottom as a gutter (`mosaic/layout.rs:255-262`).

Within a region, tiles sort question, then needs-you longest wait first, then running (`mosaic/layout.rs:210-217`). Geometry is cached and only recomputed when the viewport resizes or a session crosses the running/needs-you/idle bucket boundary (`mosaic/layout.rs:473-549`).

## 5. Palette

All constants from `mosaic/palette.rs`. Tokyo Night.

| Constant | Hex | Line | Used for |
|---|---|---|---|
| `GUTTER` | `#16161e` | 47 | screen and body background, footer clear, badge and question-badge foreground |
| `PLATE` | `#1a1b26` | 48 | region plate, aggregate chip, help popup |
| `TEXT_PRIMARY` | `#c0caf5` | 50 | too-small message, empty state, footer text, help title |
| `TEXT_SECONDARY` | `#a9b1d6` | 51 | running and needs-you tile body, last two recent-action rows, help descriptions |
| `TEXT_DIM` | `#565f89` | 52 | counts, titles, files, `you:` rows, bottom row, connector, older recent rows, header idle count |
| `LIVE` | `#9ece6a` | 53 | defined, never referenced |
| `STATUS_RUNNING` | `#7aa2f7` | 55 | running text, brand mark, help key column |
| `STATUS_QUESTION` | `#f7768e` | 56 | question text and badge background |
| `STATUS_NEEDS_YOU` | `#e0af68` | 57 | needs-you text |
| `STATUS_IDLE` | `#565f89` | 58 | idle text and idle tile body |
| `TILE_BG_QUESTION` | `#3d2230` | 60 | question tile background |
| `TILE_BG_NEEDS_YOU` | `#3a2e1b` | 61 | needs-you tile background |
| `TILE_BG_RUNNING` | `#1f2d52` | 62 | running tile background |
| `TILE_BG_IDLE` | `#1e2030` | 63 | idle tile background |
| Project accents | `#bb9af7` purple, `#9ece6a` green, `#7dcfff` cyan, `#ff9e64` orange, `#7aa2f7` blue, `#73daca` teal | 75-82 | project badge background, cycled by first-appearance index |

Glyphs, selected by a process-wide mode set from `--icons=plain`, `--no-nerd-font`, or `DASHBOARD_ICONS=plain` (`main.rs:21-30`, `palette.rs:24-45`):

| Use | Nerd | Plain | Line |
|---|---|---|---|
| Running | U+F1CE circle-notch, static | `◐ ◓ ◑ ◒` cycling on tick | 128-136 |
| Question | U+F059 question-circle | `?` | 153, 156 |
| Needs-you | U+F06A exclamation-circle | `●` | 154, 157 |
| Idle | U+F10C circle-o | `○` | 155, 158 |
| Subagent connector | U+F149 level-down | `↳` | 166-171 |
| Header mark | U+EB50 terminal | `◆` | 177-182 |

Other literal glyphs: `…` for truncation (`mosaic/ladder.rs:46`, `50`, `125`), `⋯` for the elided head of tail-kept assistant text (`mosaic/ladder.rs:158`), `·` as the separator in headers, status lines, and collapsed newlines (`text.rs:34`), `×` in the collapsed repeat suffix (`mosaic/ladder.rs:573`).

## 6. Selection, focus, navigation

Selection has no dedicated color. Every cell of the selected tile's raw rect gets `Modifier::REVERSED` toggled after the mosaic pass (`shell/app.rs:157-175`). A tile is identified by project index plus nickname, so selection follows the name across frames (`shell/nav.rs:19-23`).

Navigation order is every non-dropped tile sorted by `(y, x)`, recomputed each frame, wrapping at both ends (`shell/nav.rs:36-72`).

| Key | Action | File:line |
|---|---|---|
| `q`, `Esc`, `Ctrl+C` | quit, or close help if open | `shell/keys.rs:44-45`, `shell/app.rs:87-96` |
| `j`, `Down`, `Right` | next tile | `shell/keys.rs:47` |
| `k`, `Up`, `Left` | previous tile | `shell/keys.rs:48` |
| `?` | toggle help | `shell/keys.rs:46` |
| `]` / `[` | window plus or minus 5 minutes | `shell/keys.rs:49`, `51` |
| `}` / `{` | window plus or minus 1 minute | `shell/keys.rs:50`, `52` |
| `w` | reset window to 15 minutes | `shell/keys.rs:53` |
| `a` | show all sessions | `shell/keys.rs:54` |
| `Enter` | unmapped, no-op, but the mosaic footer still advertises "enter select" | `shell/keys.rs:34-35`, `mosaic/render.rs:630` |

Window clamps between 1 and 60 minutes and never rolls into show-all (`shell/window.rs:8-12`, `80-92`).

## 7. Animation

One tick source. The main loop blocks at most 250 milliseconds then always redraws, so elapsed-time strings advance even with no input (`shell/app.rs:36-39`, `196-223`). The tick index is `now.epoch_millis() / 250` (`mosaic/render.rs:164`).

The only moving element is the running spinner, and only in plain icon mode, cycling four quadrant glyphs (`mosaic/palette.rs:128-136`). In Nerd mode the running glyph is static and blue color carries the "active" signal. Nothing else animates. There are no transitions, fades, or debounce anywhere.

## Two things a redesign should know

The mosaic footer at `mosaic/render.rs:619-670` is dead pixels. `shell::footer::draw` clears and rewrites that same row every frame, so its key hints and right-aligned text never reach the user. The two hint strings also disagree, and the mosaic one advertises an Enter binding that does nothing.

`LIVE` at `mosaic/palette.rs:53` is the only palette constant with no consumer.
