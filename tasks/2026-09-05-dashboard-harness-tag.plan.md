# Implement the R1.8 harness-tag slot (Claude vs OpenCode)

## Status: PENDING — not started

Blocked on two user decisions before implementation (see Pre-Decisions):
the exact Claude Nerd-mode glyph codepoint (Task 1), and sign-off on the
`SessionView.show_harness` design (deviates from the delegated agent's
original four-signature-threading proposal — see Pre-Decisions rationale).

## Purpose

`docs/specs/dashboard/client.md` R1.8 reserves a "harness-tag slot" so a
tile can show which harness (OpenCode vs Claude) a session came from, but
marks the glyph/placement `[REVIEW: OPEN]`. Confirmed by grep: zero
rendering code reads `HarnessKind` anywhere in `mosaic/view.rs` or
`layout.rs` today — the data (`SessionId.harness: HarnessKind`,
`snapshot.rs:48/56`) exists but nothing displays it. User complaint: "no
where can I know which harness is running the session." This plan
implements the slot now that a second adapter (Claude) actually renders
live data.

## File Tree

```text
crates/dashboard/src/mosaic/palette.rs  # new harness_glyph() fn
crates/dashboard/src/mosaic/view.rs     # SessionView gets show_harness: bool
crates/dashboard/src/mosaic/ladder.rs   # nick_line/wide_h1 append the tag
docs/specs/dashboard/client.md          # resolve R1.8's [REVIEW: OPEN]
```

## Data Flow

```text
view::build_projects(sessions, naming, now)
  -> multi_harness = sessions.iter().map(|s| s.session_id.harness)
                             .collect::<HashSet<_>>().len() > 1   [once/frame]
  -> every SessionView built this frame carries show_harness = multi_harness

ladder::nick_line(s, wi, tick) / wide_h1(s, wi, tick)
  -> if s.show_harness { append palette::harness_glyph(s.session_id.harness) }
```

## Public Contracts

```text
palette::harness_glyph(kind: HarnessKind) -> &'static str
```
Matched on `kind.0` (a string, not an enum — `HarnessKind` is deliberately
open per `snapshot.rs:42-48` so a future third adapter can register itself
without a core-type change), with a generic fallback glyph for any
unrecognized kind. Mirrors the existing `state_glyph`/`header_glyph`
pattern in `palette.rs`.

```text
// mosaic/view.rs
pub struct SessionView {
    // ...existing fields...
    pub show_harness: bool,   // NEW — true iff >1 harness kind present this frame
}
```

## Pre-Decisions

Decision: where the show/hide computation lives
Choice: inside `view::build_projects` (`view.rs:213`), computed once from
the full `sessions` slice, stored as a field on every `SessionView` it
constructs.
Rationale: this deviates from the harness-tag-design agent's proposal
(threading a new bool param through `render.rs::draw` → `draw_tile` →
`ladder::build_tile_content` → `nick_line`/`wide_h1`, four signatures). Since
`SessionView` already flows unchanged through every one of those calls and
already carries `session_id.harness`, adding one field to `SessionView`
gets the same result with zero signature churn. `build_projects` is also
the fresh-every-frame boundary (R5.4), so this preserves "no cached
cross-frame session state" exactly like every other `SessionView` field.

Decision: color
Choice: always `palette::TEXT_DIM`, regardless of harness or session
state — same treatment as `connector_glyph()` (`palette.rs:166`).
Rationale: this is structural chrome identifying provenance, not an
attention signal; giving it a "meaningful" color would compete with R6.1's
state-color system and imply a priority that doesn't exist.

Decision: placement
Choice: append as a trailing suffix on the existing nick row —
`nick_line` (`ladder.rs:161-173`) after the nick, `wide_h1`
(`ladder.rs:910-927`) after the nick and before ` · {age}` — at wi≥12 only
(every regime that already calls `nick_line`/`wide_h1`: wide-h1, wide-h2,
compact, extended). Omitted below wi=12 (medium/narrow/tiny) — those
regimes are already content-starved; adding a second glyph there costs
real information, not spare space.
Rationale: reuses an existing line instead of adding a new one, keeping
tile height unchanged; matches R6's "never through how much screen area"
rule (visuals.md ~line 60) by not growing the tile.

Decision: exact glyph
Choice: OpenCode reuses the existing header glyph, `header_glyph()`
(`\u{eb50}` nf-cod-terminal / `◆` plain) — same mark already used for
"this is opencode" at the top-level header, so no new glyph to design for
that side.
[REVIEW: OPEN — Claude's Nerd-mode glyph is not decided. The
harness-tag-design agent proposed a "sparkle-style" glyph but explicitly
declined to guess a codepoint, correctly, since `palette.rs`'s existing
glyphs are documented as "verified against the upstream glyph table, not
guessed" (palette.rs:141). Before implementation, pick one from the actual
Nerd Font cheat sheet (nerdfonts.com/cheat-sheet) — a sparkle/AI/star glyph
in a family distinct from the Font Awesome circle-family used for state
glyphs, so it reads as "provenance" not "another state." Plain-mode
fallback can be `✦` (asterisk/sparkle, visually distinct from `◆`) pending
that choice.]

## Boundaries

IN SCOPE:
- `palette::harness_glyph`, `SessionView.show_harness`, the
  `build_projects` computation, and the `nick_line`/`wide_h1` suffix.
- Resolving R1.8's `[REVIEW: OPEN]` marker in `client.md` once the glyph
  is picked.

OUT OF SCOPE:
- NOT adding the tag to medium/narrow/tiny regimes.
- NOT adding a legend/help-popup explanation of the glyph (the existing
  help popup, `shell/help.rs`, is out of scope unless the user asks).
- NOT changing `HarnessKind` from a string newtype to an enum.

MUST NOT CHANGE:
- `HarnessAdapter` trait, `SessionId`/`HarnessKind` types (`adapter.rs`,
  `snapshot.rs`).
- Existing single-harness rendering — a dashboard with only OpenCode
  sessions must render byte-identical output to today (show_harness=false
  path must be a true no-op).

MUST FOLLOW:
- R6.1's color/glyph-redundancy rule: the tag must remain a fixed
  structural glyph, never colored by state.
- `palette.rs`'s "verified against the upstream table, not guessed" glyph
  discipline (see Pre-Decisions).

## Testing Strategy

- FEATURE TEST: `view::build_projects` with a session slice containing
  both an OpenCode-kind and a Claude-kind `SessionId` — assert every
  resulting `SessionView.show_harness == true`. THIS PROVES THE SHOW RULE.
- FEATURE TEST: same with all-OpenCode sessions — assert
  `show_harness == false` for all.
- Unit test `palette::harness_glyph` for both kinds in both `IconMode`s.
- `ladder::nick_line`/`wide_h1` snapshot-style tests (matching the existing
  `mosaic/view.rs` test pattern at line ~300) asserting the suffix appears
  when `show_harness` is true and is absent when false, at wi≥12 and is
  absent below wi=12.
- Existing single-harness render tests must produce unchanged output.

## Verification Checkpoints

| After | Verify | Fail action |
|---|---|---|
| `harness_glyph` added | unit test both kinds/modes | Fix glyph lookup before wiring |
| `show_harness` computed | feature tests above pass | Fix `build_projects` logic |
| Suffix wired into ladder | wi≥12 shows tag when multi-harness, hides otherwise; wi<12 never shows it | Fix width gate |
| Full render | existing single-harness tests unchanged; a mixed-harness fixture visibly shows both tags | Bisect which regime broke |

## Acceptance Criteria

- [ ] With only one harness kind present, no tile shows a harness glyph
      (byte-identical to pre-change output).
- [ ] With both OpenCode and Claude sessions present, every tile at wi≥12
      shows a harness glyph identifying its own kind.
- [ ] The glyph never changes color with session state.
- [ ] `client.md` R1.8's `[REVIEW: OPEN]` marker is resolved to the
      shipped glyph/placement.
- [ ] All existing dashboard tests pass; `cargo clippy` clean.

## Tasks

### Task 1: Pick the Claude Nerd-mode glyph
- **What:** Resolve the `[REVIEW: OPEN]` above — choose an exact Nerd
  Font codepoint (sparkle/AI family) plus its plain-mode fallback char.
- **Files:** none (decision only, feeds Task 2)
- **Depends on:** none
- **Agent:** you (Kai) — needs the user's sign-off on a visible glyph choice
- **Verify:** codepoint checked against nerdfonts.com/cheat-sheet, not guessed

### Task 2: Add `palette::harness_glyph`
- **What:** Implement the function per Public Contracts, using Task 1's
  glyph choice and reusing `header_glyph()` for OpenCode.
- **Files:** `crates/dashboard/src/mosaic/palette.rs`
- **Depends on:** Task 1
- **Agent:** haiku
- **Verify:** unit test both kinds/modes passes

### Task 3: Add `show_harness` to `SessionView` and compute it
- **What:** Add the field; compute `multi_harness` once in
  `build_projects` and set it on every constructed `SessionView`.
- **Files:** `crates/dashboard/src/mosaic/view.rs`
- **Depends on:** none (independent of Task 1/2)
- **Agent:** sonnet
- **Verify:** feature tests from Testing Strategy pass

### Task 4: Wire the suffix into `nick_line`/`wide_h1`
- **What:** Append `harness_glyph` when `s.show_harness` at wi≥12 per
  Pre-Decisions placement.
- **Files:** `crates/dashboard/src/mosaic/ladder.rs`
- **Depends on:** Task 2, Task 3
- **Agent:** sonnet
- **Verify:** ladder snapshot tests pass; existing single-harness tests unchanged

### Task 5: Resolve R1.8 in the spec
- **What:** Replace the `[REVIEW: OPEN]` marker in `client.md` R1.8 with
  the shipped glyph/placement description.
- **Files:** `docs/specs/dashboard/client.md`
- **Depends on:** Task 4
- **Agent:** sonnet
- **Verify:** spec reads as a description of what actually renders, no
  remaining open marker for this requirement
