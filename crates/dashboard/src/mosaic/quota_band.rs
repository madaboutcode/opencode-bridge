//! The quota band — `tasks/2026-09-06-dashboard-quota-band.design.md`'s
//! §2 render, drawn directly above the key-bar footer. Reads only
//! `crate::quota`'s public data types (`ProviderQuota`/`QuotaWindow`),
//! which is fine per this module's own doc comment in `mosaic/mod.rs`
//! ("no opencode wire type, no harness-specific knowledge") — `quota` is
//! a plain data module, not a harness adapter, so depending on it here
//! doesn't reintroduce the `mosaic`-depends-on-`shell` layering violation
//! that rule actually guards against.
//!
//! Two providers per row, `ceil(n/2)` rows, plus one blank gutter row
//! above them — see [`height`]. [`draw`] renders into that already-sized
//! rect; it never decides whether to draw, only how, so a caller that
//! gets [`height`] wrong (reserves too little, say) just clips rather
//! than panics — `set_line` is clip-safe by construction.

use std::collections::HashMap;

use ratatui::layout::Rect;
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use ratatui::Frame;

use crate::mosaic::palette::{self, IconMode};
use crate::mosaic::text::truncate_ellipsis;
use crate::quota::{ProviderQuota, QuotaWindow};
use crate::snapshot::Timestamp;

/// The bar's fixed cell count (design spec: "13-cell bar").
const BAR_CELLS: usize = 13;

/// The name field's minimum width — widened from the design spec's
/// original 9 so a second account's label (`"littleluck"`, 10 chars)
/// fits whole. At 150 cols this is the largest width that still fits
/// both provider columns: content per cell is `glyph+space` (2) +
/// `NAME_WIDTH` + `session` window (21 bar/percent + 8 countdown = 29) +
/// the gutter before `wk` (3 spaces — see [`provider_cell`]'s doc comment
/// for why it isn't 4) + `weekly` window (29) = `NAME_WIDTH + 63`; at
/// `NAME_WIDTH = 11` that's 74, exactly the left column's own width at
/// 150 cols (`(150 - 1) / 2`) and one under the right column's (75) —
/// fits both with no overflow. `display_name` still only ever shows
/// `NAME_WIDTH - 1` characters of a label, not `NAME_WIDTH` — the field's
/// own padding is the sole separator before the `5h`/`wk` label that
/// follows it, so content exactly `NAME_WIDTH` long would leave no room
/// for that padding and glue the two together (found by actually
/// rendering the fixture at the previous `NAME_WIDTH = 10`, where
/// `"littleluck"` — then exactly `NAME_WIDTH` long — rendered as
/// `"littleluck5h"` with no gap at all). At `NAME_WIDTH = 11`,
/// `"littleluck"` (10 chars) is one under that cap, so it now renders
/// whole with a real padding space after it; a label of 11 or more
/// characters still gets truncated to 10 with `…` for the same reason. A
/// stale suffix (` stale`) can still push a cell past this width — see
/// [`provider_cell`]'s doc comment — so this is a minimum, not a hard cap.
const NAME_WIDTH: usize = 11;

/// Below this column width (design spec's "a column"; a column is half
/// the band's own width — two providers per row), the countdown
/// (`· 1h03`) is dropped.
const COUNTDOWN_MIN_COL: u16 = 66;

/// Below this column width, the weekly bar is dropped entirely — only the
/// `5h` bar shows.
const WEEKLY_MIN_COL: u16 = 52;

/// Below this column width, the whole band is hidden — [`height`] returns
/// 0 and [`draw`] draws nothing.
const HIDE_MIN_COL: u16 = 30;

/// `refreshed_at_ms` older than this, relative to `now`, marks a
/// provider's cell stale (design spec: "matching OpenQuota's own rule").
const STALE_AFTER_MS: i64 = 10 * 60 * 1000;

const RED: Color = Color::Rgb(0xf7, 0x76, 0x8e);

/// Rows the band needs, or 0 when it should be hidden entirely: no
/// providers to show, or the band's column width (half of `cols`, minus
/// the one-cell left margin — see [`column_width`]) is narrower than
/// [`HIDE_MIN_COL`]. Otherwise `1 + ceil(providers.len() / 2)` — the `1`
/// is the blank gutter row the design spec puts between the mosaic body
/// and the band.
pub fn height(cols: u16, providers: &[ProviderQuota]) -> u16 {
    if providers.is_empty() {
        return 0;
    }
    if column_width(cols) < HIDE_MIN_COL {
        return 0;
    }
    let rows = (providers.len() as u16).div_ceil(2);
    1 + rows
}

/// Half of the band's usable width, after reserving one leading column as
/// a left margin — the same "one blank cell before the content starts"
/// convention `mod.rs`'s `draw_header`/`draw_footer` use (their leading
/// `" "` span). Reserving it as a margin here rather than a per-cell
/// leading space keeps both provider columns' start positions a pure
/// function of `cols`, never of either cell's own content — see [`draw`]'s
/// doc comment for why that matters.
fn column_width(cols: u16) -> u16 {
    cols.saturating_sub(1) / 2
}

/// Draws the band into `rect` — already sized by a prior [`height`] call
/// using the same `providers` and `rect.width`. Does nothing if `rect` is
/// degenerate (zero width/height) or `providers` is empty; also does
/// nothing if `rect`'s own column width is below [`HIDE_MIN_COL`], so a
/// caller that reserves space with a stale/wrong `cols` value still fails
/// safe rather than drawing a mangled band.
///
/// Each provider is drawn into its own fixed-width sub-rect: `col_width`
/// (from [`column_width`]) cells for the left provider starting at
/// `rect.x + 1`, and the remainder starting at `rect.x + 1 + col_width`
/// for the right one. Both `x` values depend only on `rect.width`, never
/// on how long either provider's own text is — a countdown of `37m`
/// versus `1d11h` changes what's drawn *inside* a cell, never where the
/// next cell starts. `window_spans` pads its own countdown field for the
/// same reason, one level down: so the `wk` bar starts at the same offset
/// within a cell regardless of the `5h` bar's countdown length.
pub fn draw(f: &mut Frame, rect: Rect, providers: &[ProviderQuota], now: Timestamp) {
    if rect.width == 0 || rect.height == 0 || providers.is_empty() {
        return;
    }
    let col_width = column_width(rect.width);
    if col_width < HIDE_MIN_COL {
        return;
    }
    let now_ms = now.epoch_millis();
    let show_countdown = col_width >= COUNTDOWN_MIN_COL;
    let show_weekly = col_width >= WEEKLY_MIN_COL;

    let inner_width = rect.width - 1;
    let left_x = rect.x + 1;
    let right_x = rect.x + 1 + col_width;
    let right_width = inner_width - col_width;

    // How many `ProviderQuota` rows share each `provider` string across
    // the *whole* slice, not just what's been seen so far — `display_name`
    // needs this up front because a provider's very first row (not just
    // its second) switches to showing its label once there's more than
    // one account to tell apart, and that can't be known mid-iteration.
    let mut total_counts: HashMap<&str, usize> = HashMap::new();
    for pq in providers {
        *total_counts.entry(pq.provider.as_str()).or_insert(0) += 1;
    }

    let mut seen: HashMap<&str, u32> = HashMap::new();
    let mut y = rect.y + 1; // row 0 is the blank gutter row.
    let last_row_y = rect.y + rect.height;
    for pair in providers.chunks(2) {
        if y >= last_row_y {
            break;
        }
        let left_name = display_name(&pair[0], &total_counts, &mut seen);
        let left_line = provider_cell(&pair[0], &left_name, now_ms, show_countdown, show_weekly);
        f.buffer_mut().set_line(left_x, y, &left_line, col_width);

        if let Some(right) = pair.get(1) {
            let right_name = display_name(right, &total_counts, &mut seen);
            let right_line = provider_cell(right, &right_name, now_ms, show_countdown, show_weekly);
            f.buffer_mut()
                .set_line(right_x, y, &right_line, right_width);
        }
        y += 1;
    }
}

/// First-seen-order account numbering, with a label override for
/// multi-account providers: the first `ProviderQuota` for a given
/// `provider` (e.g. `"codex"`) keeps the bare name when there's only one
/// account, the second gets ` 2`, the third ` 3`, and so on — design
/// spec's "second account of the same provider: name + ` 2`, ` 3` … in
/// first-seen order of `provider_id`." `seen` is threaded through by the
/// caller across the whole `providers` slice, not reset per row, so the
/// numbering is stable regardless of which row a second account lands on.
///
/// When `total_counts` says this provider has more than one account in
/// the slice — the same condition that would otherwise number this row —
/// its own `label` (if it has one) is shown instead of the provider word,
/// numbered or not; the glyph already identifies which provider it is, so
/// the label is free to be the account's own name rather than
/// "`provider` `n`". A row without a label still falls back to the
/// numbered name, and the number it falls back to is still its own
/// first-seen position — a labelled sibling earlier in the slice doesn't
/// shift it, since `seen`'s count increments for every row regardless of
/// whether that row ends up showing a label. A provider with only one
/// account never shows a label, even if OpenQuota reports one for it —
/// there's nothing to disambiguate, so the bare provider name stays.
/// Labels of `NAME_WIDTH` characters or more are truncated with
/// `truncate_ellipsis` to `NAME_WIDTH - 1` (see [`NAME_WIDTH`]'s own doc
/// comment for why it's `- 1`) rather than trusted to fit — provider
/// names are all short and known, but a label comes from OpenQuota's own
/// data and has no length bound.
fn display_name<'a>(
    pq: &'a ProviderQuota,
    total_counts: &HashMap<&'a str, usize>,
    seen: &mut HashMap<&'a str, u32>,
) -> String {
    let provider = pq.provider.as_str();
    let count = seen.entry(provider).or_insert(0);
    *count += 1;
    let has_multiple_accounts = total_counts.get(provider).copied().unwrap_or(0) > 1;
    if has_multiple_accounts {
        if let Some(label) = pq.label.as_deref().filter(|l| !l.is_empty()) {
            // `NAME_WIDTH - 1`, not `NAME_WIDTH`: `provider_cell` pads
            // this field to `NAME_WIDTH` with `{:<NAME_WIDTH$}`, and that
            // padding is the *only* separator between the name and the
            // `5h`/`wk` label that follows it — there's no literal space
            // in between. A label exactly `NAME_WIDTH` chars long would
            // fill the field with no room left to pad, gluing it directly
            // to the label that follows (`"littleluck5h"`, no gap) — this
            // cap keeps at least one padding column free on every row, at
            // the cost of one more character of a long label lost to the
            // `…`.
            return truncate_ellipsis(label, NAME_WIDTH - 1);
        }
    }
    if *count == 1 {
        provider.to_string()
    } else {
        format!("{provider} {count}")
    }
}

/// `refreshed_at_ms` older than [`STALE_AFTER_MS`] relative to `now_ms`.
fn is_stale(refreshed_at_ms: i64, now_ms: i64) -> bool {
    now_ms - refreshed_at_ms > STALE_AFTER_MS
}

/// One provider's glyph, both icon modes — design spec: codex is `⌬`
/// (U+232C) in both modes; opencode is the existing Nerd glyph in Nerd
/// mode, `◍` (U+25CD) in Plain; claude goes through the existing
/// `palette::harness_glyph`, which already returns the right thing (`❊`,
/// same codepoint both modes) for `"claude"`. Any other `provider` string
/// (a future OpenQuota provider id this band doesn't know about yet)
/// draws no glyph rather than guessing one.
fn provider_glyph(provider: &str) -> Option<&'static str> {
    match provider {
        "codex" => Some("\u{232c}"),
        "opencode" => match palette::icon_mode() {
            IconMode::Nerd => palette::harness_glyph("opencode"),
            IconMode::Plain => Some("\u{25cd}"),
        },
        "claude" => palette::harness_glyph("claude"),
        _ => None,
    }
}

/// How many points `pct` must clear the pace line (`elapsed * 100`)
/// before pace-based amber kicks in. A provider a little ahead of a
/// perfectly even burn isn't worth flagging — only one burning noticeably
/// faster than the clock is.
const PACE_AMBER_MARGIN: f32 = 15.0;

/// The fill/percent color for a used-percent value. 90 and up is always
/// the blocked red (`#f7768e` — not yet a named `palette` constant since
/// no state uses "blocked" as a color today; see `block.rs`'s module doc
/// for why blocked isn't modeled yet, so this stays a local constant
/// instead of being added to `palette` speculatively for one caller) —
/// that's about to hit the ceiling regardless of pace, so pace doesn't
/// get a say. Below that, when `elapsed` (this window's position in its
/// own period, from [`elapsed_fraction`]) is known, amber
/// (`palette::STATUS_NEEDS_YOU`) means burning faster than the clock: use
/// is more than [`PACE_AMBER_MARGIN`] points ahead of where a perfectly
/// even burn would put it (`elapsed * 100`) — a provider at 40% with only
/// 10% of its window gone is the case this exists for, one the old
/// percent-only thresholds couldn't see at all. Otherwise `TEXT_SECONDARY`.
/// When `elapsed` isn't known (no reset time, or no `period_seconds` in
/// the payload), pace can't be judged, so this falls back to the original
/// percent-only rule: amber at 70 and up, `TEXT_SECONDARY` under it.
fn fill_color(pct: f32, elapsed: Option<f32>) -> Color {
    if pct >= 90.0 {
        return RED;
    }
    let over_pace = match elapsed {
        Some(elapsed) => pct > elapsed * 100.0 + PACE_AMBER_MARGIN,
        None => pct >= 70.0,
    };
    if over_pace {
        palette::STATUS_NEEDS_YOU
    } else {
        palette::TEXT_SECONDARY
    }
}

/// How many of the bar's [`BAR_CELLS`] cells are filled for a given
/// used-percent value: `round(pct / 100 * 13)`, clamped to the cell count
/// so an out-of-range percent (shouldn't happen, but a corrupt payload
/// could produce one) still draws a legal bar instead of panicking on the
/// `repeat` call below.
fn fill_count(pct: f32) -> usize {
    let n = (pct / 100.0 * BAR_CELLS as f32).round();
    if n.is_sign_negative() || n.is_nan() {
        0
    } else {
        (n as usize).min(BAR_CELLS)
    }
}

/// The reset countdown, design spec's format: under an hour is `37m`;
/// under a day is `1h03` (no minutes shown when they're exactly zero,
/// e.g. `5h`); a day or more is `1d11h` (same zero-minutes-omitted rule
/// applied to the hours component, e.g. a `2d` reset with no leftover
/// hours would show `2d`, though no fixture exercises that). Already past
/// (`resets_at_ms <= now_ms`) shows `now`. `None` (the window has no
/// reset time — an unparseable `resetsAt`, or no window at all) shows
/// `—`.
fn format_countdown(resets_at_ms: Option<i64>, now_ms: i64) -> String {
    let Some(resets) = resets_at_ms else {
        return "\u{2014}".to_string();
    };
    let diff_ms = resets - now_ms;
    if diff_ms <= 0 {
        return "now".to_string();
    }
    let total_mins = diff_ms / 60_000;
    if total_mins < 60 {
        return format!("{total_mins}m");
    }
    let total_hours = total_mins / 60;
    let mins = total_mins % 60;
    if total_hours < 24 {
        return if mins == 0 {
            format!("{total_hours}h")
        } else {
            format!("{total_hours}h{mins:02}")
        };
    }
    let days = total_hours / 24;
    let hours = total_hours % 24;
    if hours == 0 {
        format!("{days}d")
    } else {
        format!("{days}d{hours:02}h")
    }
}

/// One provider's full cell: glyph, padded name, the `5h` bar, and
/// (`show_weekly`) the `wk` bar. `display` is the already-numbered name
/// (`display_name`'s output) — this function only appends the stale
/// suffix, it doesn't do the first-seen numbering itself. Design spec's
/// stale rule: the whole cell dims to `TEXT_DIM` and ` stale` is appended
/// after the name — which can push the name field past [`NAME_WIDTH`]
/// (`{:<NAME_WIDTH$}` only pads up to a minimum, never truncates), so a
/// stale cell runs a little wider than a fresh one. That's accepted: staleness is
/// rare enough that a slightly ragged row reads better than truncating a
/// word that tells the reader why the numbers might be wrong.
///
/// The gutter between the `5h` bar and the `wk` label is 3 spaces, not
/// the design's original 4 — one of those 4 was given to [`NAME_WIDTH`]
/// instead (9 → 11, in two steps) so a longer account label fits without
/// truncation. That's a fixed span (`Span::raw`), never padding on
/// either window's own content, so this doesn't change where the `wk`
/// bar starts relative to the `5h` bar within a row — only how much of
/// the row's 150-column budget went to the name versus the gutter.
fn provider_cell(
    pq: &ProviderQuota,
    display: &str,
    now_ms: i64,
    show_countdown: bool,
    show_weekly: bool,
) -> Line<'static> {
    let stale = is_stale(pq.refreshed_at_ms, now_ms);
    let name_color = if stale {
        palette::TEXT_DIM
    } else {
        palette::TEXT_PRIMARY
    };
    let glyph_color = if stale {
        palette::TEXT_DIM
    } else {
        palette::TEXT_SECONDARY
    };

    let mut spans: Vec<Span<'static>> = Vec::new();
    if let Some(glyph) = provider_glyph(&pq.provider) {
        spans.push(Span::styled(
            format!("{glyph} "),
            Style::new().fg(glyph_color),
        ));
    }
    let mut name_text = display.to_string();
    if stale {
        name_text.push_str(" stale");
    }
    spans.push(Span::styled(
        format!("{name_text:<NAME_WIDTH$}"),
        Style::new().fg(name_color),
    ));

    spans.extend(window_spans(
        "5h",
        pq.session.as_ref(),
        now_ms,
        show_countdown,
        stale,
    ));
    if show_weekly {
        spans.push(Span::raw("   "));
        spans.extend(window_spans(
            "wk",
            pq.weekly.as_ref(),
            now_ms,
            show_countdown,
            stale,
        ));
    }
    Line::from(spans)
}

/// The countdown field's fixed width — long enough for every value
/// [`format_countdown`] produces in practice (`4d19h` is 5 characters,
/// the longest of the fixture's own values). Left-aligned into this width
/// so that, within one provider's cell, the `wk` bar starts at the same
/// offset regardless of whether the `5h` bar's own countdown was `37m` or
/// `1d11h` — see [`draw`]'s doc comment for why a cell's *internal*
/// layout has to be content-length-independent too, not just the two
/// cells' own starting `x`.
const COUNTDOWN_WIDTH: usize = 5;

/// How far into a window's own period `now` sits, as a fraction from
/// `0.0` (the period just started) to `1.0` (it's due to reset) —
/// `pct`'s pace line for [`fill_color`] to compare against — or `None`
/// when there isn't enough information to compute it. Needs both a reset
/// time and a positive period; either missing (a window with no
/// `resetsAt`, or `period_seconds` that was absent/zero in the payload)
/// means pace can't be judged at all, not that it's zero.
///
/// The window started at `resets_at_ms - period_ms` and ends at
/// `resets_at_ms`, so this is `now`'s position in that span, clamped to
/// `0.0..=1.0` — a `now` outside the window (a stale snapshot, or a
/// payload whose `resetsAt` has already passed) still produces a legal
/// fraction at one end rather than an out-of-range value.
fn elapsed_fraction(
    resets_at_ms: Option<i64>,
    period_seconds: Option<i64>,
    now_ms: i64,
) -> Option<f32> {
    let resets_at_ms = resets_at_ms?;
    let period_seconds = period_seconds?;
    if period_seconds <= 0 {
        return None;
    }
    let period_ms = period_seconds * 1000;
    let start_ms = resets_at_ms - period_ms;
    let elapsed = (now_ms - start_ms) as f64 / period_ms as f64;
    Some(elapsed.clamp(0.0, 1.0) as f32)
}

/// The 13-cell bar itself: `fill` cells of `\u{2501}` in `color`, the rest
/// `\u{2500}` in `TEXT_DIM`.
fn bar_spans(fill: usize, color: Color) -> Vec<Span<'static>> {
    let empty = BAR_CELLS - fill;
    vec![
        Span::styled("\u{2501}".repeat(fill), Style::new().fg(color)),
        Span::styled("\u{2500}".repeat(empty), Style::new().fg(palette::TEXT_DIM)),
    ]
}

/// One `5h`/`wk` bar: label, one space, the 13-cell bar (see
/// [`bar_spans`]), one space, percent right-aligned in 4, and
/// (`show_countdown`) ` · ` plus the reset countdown, left-aligned in
/// [`COUNTDOWN_WIDTH`]. A missing window (`window` is `None` — the
/// payload had no `session`/`weekly` entry) draws as 0% with no countdown
/// rather than being skipped, so the two bars in a row always line up the
/// same way regardless of which providers happen to report which
/// windows.
///
/// Label and countdown text read `TEXT_SECONDARY` when fresh — dim enough
/// to recede behind the percent and bar, but not so dim it disappears
/// against the plate (`TEXT_DIM`'s ~2.3:1 contrast on `#1a1b26` reads as
/// unreadable in a real terminal, even though it's fine in a plain-text
/// fixture dump). A stale cell still dims everything, labels and
/// countdown included, to `TEXT_DIM` — staleness is meant to recede, not
/// just to lose its accent color. The ` · ` separator itself stays dim in
/// both cases; it's punctuation, not a value.
fn window_spans(
    label: &str,
    window: Option<&QuotaWindow>,
    now_ms: i64,
    show_countdown: bool,
    stale: bool,
) -> Vec<Span<'static>> {
    let pct = window.map(|w| w.used_percent).unwrap_or(0.0);
    let resets_at_ms = window.and_then(|w| w.resets_at_ms);
    let period_seconds = window.and_then(|w| w.period_seconds);
    let elapsed = elapsed_fraction(resets_at_ms, period_seconds, now_ms);
    let fill = fill_count(pct);
    let color = if stale {
        palette::TEXT_DIM
    } else {
        fill_color(pct, elapsed)
    };
    let text_color = if stale {
        palette::TEXT_DIM
    } else {
        palette::TEXT_SECONDARY
    };

    let mut spans = vec![Span::styled(
        format!("{label} "),
        Style::new().fg(text_color),
    )];
    spans.extend(bar_spans(fill, color));
    spans.push(Span::raw(" "));
    spans.push(Span::styled(
        format!("{:>4}", format!("{}%", pct.round() as i64)),
        Style::new().fg(color),
    ));
    if show_countdown {
        spans.push(Span::styled(" \u{b7} ", Style::new().fg(palette::TEXT_DIM)));
        spans.push(Span::styled(
            format!(
                "{:<COUNTDOWN_WIDTH$}",
                format_countdown(resets_at_ms, now_ms)
            ),
            Style::new().fg(text_color),
        ));
    }
    spans
}

#[cfg(test)]
#[path = "quota_band_tests.rs"]
mod tests;
