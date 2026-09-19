//! Project frame border + tile dispatch — `tasks/2026-09-06-dashboard-ux
//! -redesign.design.md`, "Chosen direction" -> "Project frame"/"Session
//! block"'s "occupy the tile rects the existing squarify pass already
//! produces" instruction.
//!
//! Geometry is 100% reused, never recomputed: `rc: &RegionContent` and its
//! `tiles: &[TileLayout]` come straight from `layout::LayoutCache::
//! get_or_compute`. The arithmetic here proves the rounded box fits inside
//! the rects `layout.rs` already computes:
//!
//! - `RegionLayout::raw` is the *full* squarify allocation for a project;
//!   two adjacent regions' `raw` rects share an exact edge with zero gap
//!   between them (`layout.rs::squarify_2to1`'s own doc comment: edges are
//!   snapped so neighbors tile exactly).
//! - A drawn box can't share a column/row with a neighboring region's own
//!   box the same way — two rounded corners or two vertical bars touching
//!   reads as one thick seam, not two frames. So this module reserves one
//!   *additional* blank column and row beyond what `inset` reserves,
//!   entirely on its own side of the shared edge: the box (top border,
//!   left/right sides, bottom border) is drawn within `raw` shrunk by one
//!   extra column and row — right border at `raw.width - 2` (not `- 1`),
//!   bottom border at `raw.height - 2` — leaving `raw`'s true last column
//!   and row untouched, blank `GUTTER`, the gap the next region's own box
//!   renders flush against. Tile content already has two free columns of
//!   slack before the old (width - 1) border position, so the width
//!   shrink costs it nothing; the height shrink has no such slack
//!   (`draw_tile` below shortens every tile's content by one row so its
//!   last content row never reaches the new bottom-border row).

use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::Frame;

use crate::mosaic::layout::{AggregateChip, RegionContent, RegionKind, TileLayout};
use crate::mosaic::palette;
use crate::mosaic::report::{BottomRowReport, RegionReport, TileReport};
use crate::mosaic::text::truncate_ellipsis;
use crate::mosaic::view::{ProjectView, State};

use super::block;
use super::SelectedTile;

fn state_counts(project: &ProjectView) -> (usize, usize) {
    let mut need = 0usize;
    let mut run = 0usize;
    for s in &project.sessions {
        match s.state {
            State::Question | State::NeedsYou | State::Permission => need += 1,
            State::Running => run += 1,
            State::Unknown => {}
            // Stale is deliberately not tallied into `run` — it is a lease-
            // expired, unconfirmed badge, not a real running-session count —
            // nor into `need`, since it carries no wait for the user to
            // resolve. It still renders its own distinct tile (`block.rs`'s
            // `Bucket::Stale`); only this project-header aggregate count
            // leaves it out, same as `Idle`.
            State::Stale | State::Idle => {}
        }
    }
    (need, run)
}

/// Draws one project region: the frame's top border+title line always,
/// then — for a `Full`-kind region only — the box's remaining three sides
/// plus every tiled session's block. `RegionKind::Summary` (design: "If
/// the region is a Summary or the aggregate chip, draw the frame top
/// border only with the name and counts") returns right after the top
/// line, drawing nothing else for a Summary region.
pub(super) fn draw_region(
    f: &mut Frame,
    projects: &[ProjectView],
    rc: &RegionContent,
    tick: usize,
    scan_ms: u64,
    selected: Option<&SelectedTile>,
) -> RegionReport {
    let project = &projects[rc.region.project_idx];
    let identity = palette::identity_color(rc.region.project_idx);
    let (need, run) = state_counts(project);
    let untiled = rc.idle_count + rc.overflow_count;

    draw_border_top(
        f,
        rc.region.raw,
        &project.name,
        identity,
        need,
        run,
        untiled,
    );

    let base = |tiles| RegionReport {
        project_name: project.name.clone(),
        project_idx: rc.region.project_idx,
        raw: rc.region.raw,
        plate: rc.region.plate,
        kind: rc.region.kind,
        weight: rc.region.weight,
        aspect: rc.region.aspect_ratio(),
        tag_counts_shown: true,
        bottom_row: rc.bottom_row_rect.map(|_| BottomRowReport {
            idle_overflow_count: rc.idle_count,
            session_overflow_count: rc.overflow_count,
        }),
        tiles,
    };

    if rc.region.kind == RegionKind::Summary {
        return base(vec![]);
    }

    draw_box_sides(f, rc.region.raw);

    let tiles: Vec<TileReport> = rc
        .tiles
        .iter()
        .map(|t| {
            draw_tile(
                f,
                project,
                t,
                tick,
                scan_ms,
                selected,
                rc.region.project_idx,
            )
        })
        .collect();

    base(tiles)
}

fn draw_tile(
    f: &mut Frame,
    project: &ProjectView,
    t: &TileLayout,
    tick: usize,
    scan_ms: u64,
    selected: Option<&SelectedTile>,
    project_idx: usize,
) -> TileReport {
    let session = &project.sessions[t.session_idx];
    let plate = t.plate;
    // FALLBACK-OK: squarify can hand back a zero-size plate at extreme
    // session counts; report it as dropped rather than assert.
    if plate.width == 0 || plate.height == 0 {
        return TileReport {
            session_id: session.session_id.clone(),
            session_nick: session.nick.clone(),
            raw: t.raw,
            weight: t.weight,
            wi: 0,
            h: 0,
            regime: "dropped",
            blocks_rendered: vec![],
            blank_rows_left: 0,
            dropped: true,
        };
    }
    let wi = plate.width.saturating_sub(2);
    // One row shorter than the tile's own raw plate: the bottommost tiles
    // in a region would otherwise reach the exact row `draw_box_sides` now
    // draws the region's bottom border on (module doc comment) — this
    // keeps every tile's content, not just the bottom row's, one row
    // short of that so the reserved gap row is never written into. Never
    // shrunk to 0 at `plate.height == 1` — a fully dropped tile is worse
    // than one that risks touching the border row in that already-
    // degenerate case (`layout::TILE_MIN_H` is 5; this only matters below
    // that floor).
    let h = if plate.height > 1 {
        plate.height - 1
    } else {
        plate.height
    };
    let text_x = plate.x + 1;
    let is_selected = selected
        .map(|sel| sel.project_idx == project_idx && sel.nick == session.nick)
        .unwrap_or(false);
    let report = block::render(
        f,
        session,
        text_x,
        plate.y,
        wi,
        h,
        // Stripe height: the tile's full plate height, not the
        // one-row-shorter content height `h`. The stripe sits in the inset
        // column left of text, so it reaches the box's last interior row
        // (H1 fix, 2026-09-08) while text still stops one row short of the
        // region's bottom border.
        plate.height,
        tick,
        is_selected,
        scan_ms,
    );
    TileReport {
        session_id: session.session_id.clone(),
        session_nick: session.nick.clone(),
        raw: t.raw,
        weight: t.weight,
        wi,
        h,
        regime: report.regime,
        blocks_rendered: report.blocks_rendered,
        blank_rows_left: report.blank_rows_left,
        dropped: false,
    }
}

/// The lone top-border-plus-title line, shared by a `Full` region's box,
/// a `Summary` region's single visible line, and the aggregate chip.
#[allow(clippy::too_many_arguments)]
fn draw_border_top(
    f: &mut Frame,
    rect: Rect,
    name: &str,
    identity: Color,
    need: usize,
    run: usize,
    untiled: usize,
) {
    // FALLBACK-OK: layout.md R9.2's "leave it blank rather than assert"
    // rule — a zero-size region/tile rect is squarify's own
    // degenerate-allocation output.
    if rect.width == 0 || rect.height == 0 {
        return;
    }
    // One column narrower than the full allocation, reserving `rect`'s
    // true last column as the blank inter-region gap (module doc comment)
    // — a neighboring region to the right draws flush against that blank
    // column instead of this one's own right edge.
    let draw_width = rect.width.saturating_sub(1);
    let width = draw_width as usize;

    let mut count_bits: Vec<(String, Color)> = Vec::new();
    if need > 0 {
        count_bits.push((format!("\u{25cf} {need}"), palette::STATUS_NEEDS_YOU));
    }
    if run > 0 {
        // Static, not animated — a count, not "this one thing is running
        // right now" (`palette::running_glyph`'s doc comment).
        count_bits.push((
            format!("{} {run}", palette::running_static_glyph()),
            palette::STATUS_RUNNING,
        ));
    }
    let counts_len: usize = count_bits
        .iter()
        .map(|(t, _)| t.chars().count())
        .sum::<usize>()
        + count_bits.len().saturating_sub(1) * 2;
    let untiled_text = if untiled > 0 {
        format!("+{untiled}")
    } else {
        String::new()
    };
    let mut right_len = counts_len;
    if !untiled_text.is_empty() {
        right_len += untiled_text.chars().count() + if counts_len > 0 { 3 } else { 0 };
    }
    let right_total_len = if right_len > 0 { right_len + 4 } else { 3 }; // " ─╮" (3) plus a leading space when there's content.

    let left_prefix = "\u{256d}\u{2500} "; // "╭─ "
    let fixed = left_prefix.chars().count() + 1 /* space after name */ + right_total_len;
    let name_budget = width.saturating_sub(fixed).max(1);
    let name_shown = truncate_ellipsis(name, name_budget);

    let mut spans: Vec<Span<'static>> = vec![
        Span::styled(left_prefix, Style::new().fg(palette::TEXT_DIM)),
        // Design ("Color by status, with restraint"), 2026-09-06: the
        // identity dot is dropped — the project name carries the identity
        // hue on its own now (every signal once), so a project is still
        // findable by color as well as by name, with one fewer glyph.
        Span::styled(
            name_shown.clone(),
            Style::new().fg(identity).add_modifier(Modifier::BOLD),
        ),
        Span::raw(" "),
    ];
    let used = left_prefix.chars().count() + name_shown.chars().count() + 1;
    let fill_len = width.saturating_sub(used + right_total_len);
    if fill_len > 0 {
        spans.push(Span::styled(
            "\u{2500}".repeat(fill_len),
            Style::new().fg(palette::TEXT_DIM),
        ));
    }
    for (i, (t, color)) in count_bits.iter().enumerate() {
        if i > 0 {
            spans.push(Span::styled("  ", Style::new().fg(palette::TEXT_DIM)));
        }
        spans.push(Span::styled(
            t.clone(),
            Style::new().fg(*color).add_modifier(Modifier::BOLD),
        ));
    }
    if !untiled_text.is_empty() {
        if !count_bits.is_empty() {
            spans.push(Span::styled(" \u{b7} ", Style::new().fg(palette::TEXT_DIM)));
        } else {
            spans.push(Span::raw(" "));
        }
        spans.push(Span::styled(
            untiled_text,
            Style::new().fg(palette::TEXT_DIM),
        ));
    }
    spans.push(Span::styled(
        " \u{2500}\u{256e}",
        Style::new().fg(palette::TEXT_DIM),
    )); // " ─╮"

    let line = Line::from(spans);
    f.buffer_mut().set_line(rect.x, rect.y, &line, draw_width);
}

/// Left/right vertical borders for every interior row, plus the bottom
/// border row — everything the top-border line above doesn't already
/// cover. Only called for `Full`-kind regions.
///
/// Both the right border column and the bottom border row sit one cell
/// inside `raw`'s true right/bottom edge (`- 2`, not `- 1`) — the same
/// extra-column/row gap `draw_border_top` reserves on the top edge, kept
/// consistent on all four sides so the box's own right/bottom edges line
/// up with its top edge's shorter width (module doc comment). `draw_tile`
/// shortens tile content by one row to match, so nothing draws into the
/// row this frees up.
fn draw_box_sides(f: &mut Frame, raw: Rect) {
    if raw.height < 3 || raw.width < 3 {
        return;
    }
    let left_x = raw.x;
    let right_x = raw.x + raw.width - 2;
    let bottom_y = raw.y + raw.height - 2;
    let dim = Style::new().fg(palette::TEXT_DIM);
    for y in (raw.y + 1)..bottom_y {
        f.buffer_mut().set_string(left_x, y, "\u{2502}", dim); // │
        if right_x > left_x {
            f.buffer_mut().set_string(right_x, y, "\u{2502}", dim);
        }
    }
    let width = (raw.width - 1) as usize; // matches draw_border_top's draw_width
    let middle = "\u{2500}".repeat(width.saturating_sub(2));
    let bottom = format!("\u{2570}{middle}\u{256f}"); // ╰───╯
    let clipped: String = bottom.chars().take(width).collect();
    f.buffer_mut().set_string(raw.x, bottom_y, &clipped, dim);
}

/// R9.2's third degrade step: projects that didn't fit
/// even as a `Summary` frame get folded into one aggregate line, styled
/// the same as any other frame's top border (no project identity, so the
/// name renders `TEXT_DIM` rather than a cycled hue — there's no single
/// project this line stands for).
pub(super) fn draw_aggregate(f: &mut Frame, agg: &AggregateChip) {
    if agg.raw.width == 0 || agg.raw.height == 0 {
        return;
    }
    let name = format!("+{} projects", agg.project_indices.len());
    draw_border_top(
        f,
        agg.raw,
        &name,
        palette::TEXT_DIM,
        0,
        0,
        agg.session_count,
    );
}

#[cfg(test)]
#[path = "frame_tests.rs"]
mod tests;
