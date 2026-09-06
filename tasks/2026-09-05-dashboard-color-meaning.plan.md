# Give dashboard colors/icons consistent meaning; add Powerline separators

## Status: PENDING — not started

Two taste decisions need your pick before Tasks 3 and 5 can run (idle's
color, the Powerline separator codepoint — see Pre-Decisions); Tasks 1, 2,
and 4 have no open decisions and could start independently.

## Purpose

Audit of `mosaic/palette.rs`, `view.rs`, `render.rs`, `ladder.rs` against
`docs/specs/dashboard/visuals.md`'s stated color rules found: attention-state
coloring (question/needs-you/running/idle) is consistently applied and
matches R6.1/R6.7. Everything else has one of four problems, each confirmed
directly in code:

1. `STATUS_IDLE` (`palette.rs:58`) is byte-identical to `TEXT_DIM`
   (`palette.rs:52`) — idle sessions have no color identity of their own,
   only a glyph.
2. `TEXT_SECONDARY` (`palette.rs:51`) serves two unrelated roles: a
   state-linked tile-body color (`TILE_BODY_NEEDS_YOU`/`TILE_BODY_RUNNING`,
   `palette.rs:71-72`) and an unrelated "most recent N actions" recency
   emphasis elsewhere in the elastic action list — one constant, two
   meanings.
3. `LIVE` (`palette.rs:53`, green) is defined and has zero call sites in
   the crate.
4. R5.11 and `render.rs`'s own comment both say the project accent colors
   the tag's *name text*; the actual code (`render.rs:293-299`) puts the
   accent on the badge *background* and renders the name in `GUTTER`
   (dark) for contrast. Confirmed directly — this is a real mismatch, not
   an audit-agent error.

Separately: Nerd-mode icons today (`state_glyph`, `header_glyph`,
`connector_glyph`) are real Nerd Font codepoints but are single-symbol Font
Awesome/Codicon glyphs, not Powerline. The Powerline separator range
(`\u{e0b0}`-`\u{e0d4}`, angled/arrow segment dividers) is unused anywhere.
The user has Powerline fonts installed and wants them used — this plan adds
them only where a genuine segment boundary exists (project tag row,
header), not inside tile body content, per the audit's recommendation.

## File Tree

```text
crates/dashboard/src/mosaic/palette.rs   # new/renamed constants, glyphs
crates/dashboard/src/mosaic/render.rs    # tag-row/header separator glyphs
docs/specs/dashboard/visuals.md          # fix R5.11 wording to match shipped behavior
```

## Public Contracts

```text
palette::STATUS_IDLE: Color              // changes value, no longer == TEXT_DIM
palette::TEXT_RECENCY: Color             // NEW — was the second use of TEXT_SECONDARY
palette::tag_separator_glyph() -> &'static str   // NEW — Powerline chevron, both IconModes
palette::header_separator_glyph() -> &'static str // NEW — same, for header segments
```
`LIVE` is removed (dead code) unless Task 1 below finds an intended use
the audit missed.

## Pre-Decisions

Decision: idle's color
[REVIEW: OPEN — needs the user's pick, this is a taste call.] Options: (a)
a desaturated version of one of the existing hues (e.g. a muted
blue-violet distinct from `TEXT_DIM`'s slate), (b) reuse the dead `LIVE`
green inverted/desaturated, (c) a new neutral hue not yet in the palette
(e.g. a soft gray-cyan). Whatever is picked must stay visually calmer than
the three active states (question/needs-you/running) — idle should never
outrank them for attention — but must be distinguishable from plain
chrome (`TEXT_DIM`) by color alone, not just by its glyph.
Rationale for flagging rather than picking: the user explicitly said
"colors have meaning" and "haphazard" is the complaint being fixed — a
silently-chosen idle hue risks becoming the fifth ad hoc color.

Decision: `TEXT_SECONDARY` split
Choice: keep `TEXT_SECONDARY`'s RGB value for the state-linked tile-body
role (`TILE_BODY_NEEDS_YOU`/`TILE_BODY_RUNNING`); introduce `TEXT_RECENCY`
as a separate named constant (same RGB value initially) for the "most
recent N actions" emphasis use; repoint that call site to the new name.
Rationale: makes the two meanings independently changeable later without
grep-and-pray; zero visual change today (same color), pure naming fix.

Decision: `LIVE`
Choice: delete it, pending Task 1 confirming it's truly unused (not a
recent addition awaiting a caller).
Rationale: a defined-but-unused color is exactly the kind of ad hoc drift
this cleanup is meant to remove; if it turns out to be intended for
something (e.g. a "just connected" flash), that's a separate feature to
design, not a reason to keep dead code now.

Decision: R5.11 doc-vs-code mismatch direction
Choice: fix the *spec and the code comment* to match the shipped behavior
(accent-as-badge-background, name text in `GUTTER`) — do not change the
rendering.
Rationale: badge-background-with-contrasting-text is more legible at a
glance in a dense tag row than colored text on the existing dark `PLATE`
background; there's no evidence the text-color version was ever tried or
preferred, only that the spec was never updated after the badge approach
shipped. Changing working, presumably-deliberate rendering to match stale
prose would be backwards.

Decision: Powerline glyph placement
Choice: (a) between the project name badge and its session count in the
tag row (`draw_tag_row`, `render.rs:267-`) — a genuine segment boundary
already rendered as plain text (`" {name} " ... "{count}"`, see
`render.rs:283-299`); (b) between logical segments of the header
(`render.rs`'s header draw path, wherever `header_glyph()` currently sits
next to the " opencode " label) if the header gains more than one segment
— otherwise skip the header for now since it currently has only one
segment and a separator with nothing to separate is noise.
[REVIEW: OPEN — exact codepoint. Options from the standard Powerline
range: `\u{e0b0}` (solid right-pointing triangle, the most common
"segment end" glyph) vs `\u{e0b1}` (thin/outline variant) vs `\u{e0b8}`
family (angled variants). Pick against the same "verified, not guessed"
discipline as the existing glyphs (palette.rs:141) — check the codepoint
renders correctly with the user's actual installed Powerline font before
locking it in.]
Rationale for two separate opens: this is exactly the kind of taste/visual
decision `impeccable-design`-style review says should go through the user,
not get silently picked.

## Boundaries

IN SCOPE:
- The four fixes above (idle color, `TEXT_SECONDARY` split, `LIVE`
  removal, R5.11 wording correction).
- Two new Powerline-separator glyph functions and their two call sites
  (tag row, and header only if it gains a second segment).

OUT OF SCOPE:
- NOT a 256-color/truecolor change — audit recommendation is to keep
  24-bit truecolor (a downgrade to indexed 256 would force snapping 6
  project colors + 4 state colors onto the xterm-256 cube for no benefit
  this codebase has evidence it needs).
- NOT adding Powerline separators inside tile body/status/action lines
  (not segmented UI — would add noise, per audit recommendation).
- NOT redesigning the attention-state palette (question/needs-you/running)
  — audit found that system already consistent.

MUST NOT CHANGE:
- `TILE_BG_*`, `STATUS_QUESTION`/`STATUS_NEEDS_YOU`/`STATUS_RUNNING` values
  or their call sites.
- `project_color`/`PROJECT_COLORS` cycle or its "badge only" placement rule.
- Plain-mode (`IconMode::Plain`) glyph set for anything not explicitly
  listed above — Powerline glyphs are Nerd-mode only; plain mode needs a
  plain-text separator fallback (e.g. `|` or `›`) wherever a Powerline
  glyph is added, exactly like every other `IconMode` pair in `palette.rs`.

MUST FOLLOW:
- `palette.rs`'s existing glyph discipline: every new glyph is verified
  against the real cheat sheet/font, never guessed, and documented with a
  one-line comment explaining the choice (matching `state_glyph`'s doc
  comment style).
- R6.1's redundancy rule: any new color must not be the *only* signal for
  something already distinguishable by glyph/text.

## Testing Strategy

- FEATURE TEST: unit test asserting `palette::STATUS_IDLE !=
  palette::TEXT_DIM` (locks in that idle finally has its own identity —
  this test would have failed before this plan).
- FEATURE TEST: unit test on `draw_tag_row` (or a render snapshot test)
  asserting the Powerline separator glyph appears between name and count
  in Nerd mode, and the plain fallback appears in Plain mode.
- Grep-based check (can be a `#[test]` using `include_str!` or just a CI
  grep step) confirming zero remaining references to `palette::LIVE`
  after removal.
- Existing render/ladder/palette tests must pass with `TEXT_SECONDARY`'s
  value unchanged (the split renames one call site, doesn't change RGB).

## Verification Checkpoints

| After | Verify | Fail action |
|---|---|---|
| Idle color decided (user) | value differs from `TEXT_DIM`, still calmer than active states | Re-pick before wiring into `STATUS_IDLE` |
| `STATUS_IDLE` updated | idle tiles visibly distinct from plain chrome in a manual render | Adjust hue/saturation |
| `TEXT_RECENCY` split | recency call site repointed; feature test passes | Fix call-site grep |
| `LIVE` removed | crate builds with zero warnings about unused `pub const` | Confirm truly dead first |
| R5.11 doc fix | spec wording matches `render.rs:293-299`'s actual behavior | Re-read code before re-wording |
| Powerline glyph picked (user) | renders correctly in the user's actual terminal/font | Try alternate codepoint |
| Tag-row separator wired | Nerd mode shows glyph, Plain mode shows fallback char | Fix `IconMode` match arm |

## Acceptance Criteria

- [ ] `STATUS_IDLE` has its own RGB value, distinct from `TEXT_DIM`.
- [ ] `TEXT_SECONDARY` and `TEXT_RECENCY` are separately named constants
      (value may still match at first).
- [ ] `palette::LIVE` no longer exists (or a real caller was found and
      documented instead).
- [ ] `visuals.md` R5.11's wording matches what actually renders
      (badge background, not name-text color).
- [ ] The project tag row shows a Powerline separator glyph between name
      and count in Nerd mode, with a plain-text fallback in Plain mode.
- [ ] No Powerline glyph appears inside any tile's body/status/action
      content.
- [ ] All existing dashboard tests pass; `cargo clippy` clean.

## Tasks

### Task 1: Confirm `LIVE` is truly dead
- **What:** Grep the full workspace (not just `crates/dashboard/src`) for
  `palette::LIVE` / `LIVE`; if genuinely uncalled, remove it.
- **Files:** `crates/dashboard/src/mosaic/palette.rs`
- **Depends on:** none
- **Agent:** haiku
- **Verify:** `cargo build` clean, no unused-const warning suppressed elsewhere

### Task 2: Split `TEXT_SECONDARY` / `TEXT_RECENCY`
- **What:** Add `TEXT_RECENCY` (same RGB as `TEXT_SECONDARY` initially),
  repoint the "most recent N actions" call site to it.
- **Files:** `crates/dashboard/src/mosaic/palette.rs`, whichever
  `ladder.rs`/`render.rs` call site renders the recent-actions list
- **Depends on:** none
- **Agent:** sonnet (needs to locate the exact recency call site correctly)
- **Verify:** existing action-list tests unchanged; new constant compiles

### Task 3: Get the user's idle-color decision, then wire it
- **What:** Resolve the `[REVIEW: OPEN]` idle-color decision above; set
  `STATUS_IDLE` to the chosen value.
- **Files:** `crates/dashboard/src/mosaic/palette.rs`
- **Depends on:** none (decision), then trivial to wire
- **Agent:** you (Kai) for the decision; haiku for the mechanical edit
- **Verify:** feature test `STATUS_IDLE != TEXT_DIM` passes

### Task 4: Fix R5.11 doc/comment mismatch
- **What:** Reword `visuals.md` R5.11 and the `render.rs:244-246` comment
  to describe badge-background-with-contrasting-text, matching shipped code.
- **Files:** `docs/specs/dashboard/visuals.md`, `crates/dashboard/src/mosaic/render.rs`
- **Depends on:** none
- **Agent:** sonnet
- **Verify:** re-read both against `render.rs:293-299`, confirm agreement

### Task 5: Get the user's Powerline glyph decision, then add tag-row separator
- **What:** Resolve the `[REVIEW: OPEN]` codepoint above (test it renders
  in the user's terminal); implement `tag_separator_glyph()` and wire it
  into `draw_tag_row` between name and count, with a plain-mode fallback.
- **Files:** `crates/dashboard/src/mosaic/palette.rs`,
  `crates/dashboard/src/mosaic/render.rs`
- **Depends on:** none for the decision; independent of Tasks 1-4
- **Agent:** you (Kai) for the decision + a visual check; sonnet for the wiring
- **Verify:** feature test from Testing Strategy passes; manual look in a
  real terminal confirms it renders as a triangle/chevron, not tofu
