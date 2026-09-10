//! The quota band — renders the provider-agnostic `Vec<AccountQuota>` shape
//! (`crate::quota::model`, T01) directly above the key-bar footer. Extends
//! `tasks/2026-09-06-dashboard-quota-band.design.md`'s original renderer
//! per `tasks/2026-09-06-dashboard-native-quota.design.md` §6 (Render layer
//! contract, T06): R10's session/weekly toggle collapses each account's
//! cell from two bars (`5h` and `wk`, always both shown) down to one — the
//! toggle swaps *which window* fills that one bar; it never draws both at
//! once (design §1: "One bar, one width, in both session and weekly mode
//! ... the toggle swaps which window fills the same cell, it never adds a
//! row"). The 13-cell bar mechanics, pace colour, stale dimming, and the
//! width-degradation *concept* (R11) all survive unchanged from the old
//! design; only what feeds them (one `windows` map instead of two named
//! fields) and how many bars a row draws are new.
//!
//! Two accounts per row, `ceil(n/2)` rows, plus one blank gutter row above
//! them — see [`height`]. [`draw`] renders into that already-sized rect; it
//! never decides whether to draw, only how, so a caller that gets [`height`]
//! wrong (reserves too little, say) just clips rather than panics —
//! `set_line` is clip-safe by construction.

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use ratatui::Frame;

use crate::mosaic::palette::{self, IconMode};
use crate::mosaic::text::truncate_ellipsis;
use crate::quota::model::{AccountQuota, QuotaWindow, QuotaWindowStatus, RowState, WindowKind};
use crate::snapshot::Timestamp;

/// The bar's fixed cell count (design spec: "13-cell bar").
const BAR_CELLS: usize = 13;

/// The normal name field width. The 150-column layout has enough
/// room for the full qualified Codex labels `codex/littleluck` (16 cells) and
/// `codex/biztier` (13 cells), plus one padding cell before the window label.
/// A constrained column derives a smaller field from the same fixed cell
/// payload; `display_name` always uses at most `name_width - 1` content cells.
/// A longer label is truncated without dropping the provider prefix. The
/// single-account `opencode-go` provider also remains whole with room to
/// spare in the normal layout. Collapsing to one window per row (R10) leaves
/// enough slack for this fixed-width field without changing the two-column
/// layout.
const NAME_WIDTH: usize = 17;

/// Below this column width (a column is half the band's own width — two
/// accounts per row), the countdown (`· 1h03`) is dropped.
const COUNTDOWN_MIN_COL: u16 = 66;

/// Below this column width, the whole band is hidden — [`height`] returns
/// 0 and [`draw`] draws nothing.
const HIDE_MIN_COL: u16 = 30;

/// `last_success_at` older than this, relative to `now`, marks a row stale
/// (design spec: "matching OpenQuota's own rule"; unchanged threshold,
/// `STALE_THRESHOLD` in the native-quota scheduler design).
const STALE_AFTER_MS: i64 = 10 * 60 * 1000;

const RED: Color = Color::Rgb(0xf7, 0x76, 0x8e);

/// Which window every row currently shows — R10's session/weekly toggle
/// (native-quota design §6, Render layer contract): one global mode, not
/// per-row. Session is the default (design §1: "a live 5h-session bar by
/// default, toggleable to a weekly bar").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WindowMode {
    #[default]
    Session,
    Weekly,
}

impl WindowMode {
    fn kind(self) -> WindowKind {
        match self {
            WindowMode::Session => WindowKind::Session,
            WindowMode::Weekly => WindowKind::Weekly,
        }
    }

    /// `w`'s new binding (`shell::keys`): only two states, so toggling is
    /// just picking the other one.
    pub fn toggled(self) -> WindowMode {
        match self {
            WindowMode::Session => WindowMode::Weekly,
            WindowMode::Weekly => WindowMode::Session,
        }
    }

    fn label(self) -> &'static str {
        match self {
            WindowMode::Session => "5h",
            WindowMode::Weekly => "wk",
        }
    }
}

/// Rows the band needs, or 0 when it should be hidden entirely: no accounts
/// to show, or the band's column width (half of `cols`, minus the one-cell
/// left margin — see [`column_width`]) is narrower than [`HIDE_MIN_COL`].
/// Otherwise `1 + ceil(accounts.len() / 2)` — the `1` is the blank gutter
/// row the design spec puts between the mosaic body and the band. Doesn't
/// depend on [`WindowMode`]: toggling which window shows never changes row
/// count (design §1's "it never adds a row").
pub fn height(cols: u16, accounts: &[AccountQuota]) -> u16 {
    if accounts.is_empty() {
        return 0;
    }
    if column_width(cols) < HIDE_MIN_COL {
        return 0;
    }
    let rows = (accounts.len() as u16).div_ceil(2);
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

/// The shared name field must leave room for the fixed account glyph, window
/// label, bar, percent, and (when enabled) countdown fields. Both account
/// columns use this width so the same layout remains valid on the narrower
/// left column of an odd inner width.
fn name_field_width(col_width: u16, show_countdown: bool) -> usize {
    // "glyph " + "5h/wk " + bar + " " + the four-cell percent field.
    let fixed_width = 2 + 3 + BAR_CELLS + 1 + 4;
    let fixed_width = if show_countdown {
        fixed_width + 3 + STATUS_WIDTH
    } else {
        fixed_width
    };
    assert!(
        usize::from(col_width) >= fixed_width,
        "visible quota column must fit its fixed fields"
    );
    (usize::from(col_width) - fixed_width).min(NAME_WIDTH)
}

/// Draws the band into `rect` — already sized by a prior [`height`] call
/// using the same `accounts` and `rect.width`. Does nothing if `rect` is
/// degenerate (zero width/height) or `accounts` is empty; also does
/// nothing if `rect`'s own column width is below [`HIDE_MIN_COL`], so a
/// caller that reserves space with a stale/wrong `cols` value still fails
/// safe rather than drawing a mangled band.
///
/// Each account is drawn into its own fixed-width sub-rect: `col_width`
/// (from [`column_width`]) cells for the left account starting at
/// `rect.x + 1`, and the remainder starting at `rect.x + 1 + col_width`
/// for the right one. Both `x` values depend only on `rect.width`, never
/// on how long either account's own text is.
///
/// `mode` picks the one window every row shows this frame (R10) — see
/// [`WindowMode`]. In `Weekly` mode the band's otherwise-blank gutter row
/// (row 0) also gets a short marker (design §6, R10.1's redundant signal) —
/// see [`draw_mode_marker`].
pub fn draw(
    f: &mut Frame,
    rect: Rect,
    accounts: &[AccountQuota],
    now: Timestamp,
    mode: WindowMode,
) {
    if rect.width == 0 || rect.height == 0 || accounts.is_empty() {
        return;
    }
    let col_width = column_width(rect.width);
    if col_width < HIDE_MIN_COL {
        return;
    }
    let now_ms = now.epoch_millis();
    let show_countdown = col_width >= COUNTDOWN_MIN_COL;
    let name_width = name_field_width(col_width, show_countdown);

    let inner_width = rect.width - 1;
    let left_x = rect.x + 1;
    let right_x = rect.x + 1 + col_width;
    let right_width = inner_width - col_width;

    // How many `AccountQuota` rows share each `provider_id` across the
    // *whole* slice, not just what's been seen so far — `display_name`
    // needs this up front because a provider's very first row (not just
    // its second) switches to showing its label once there's more than
    // one account to tell apart, and that can't be known mid-iteration.
    let mut total_counts: HashMap<&str, usize> = HashMap::new();
    for aq in accounts {
        *total_counts.entry(aq.account.provider_id).or_insert(0) += 1;
    }

    if mode == WindowMode::Weekly {
        draw_mode_marker(
            f,
            Rect {
                x: rect.x,
                y: rect.y,
                width: rect.width,
                height: 1,
            },
        );
    }

    let last_row_y = rect.y + rect.height;
    for (y, pair) in (rect.y + 1..last_row_y).zip(accounts.chunks(2)) {
        let left_name = display_name(&pair[0], &total_counts, name_width);
        let left_line = provider_cell(
            &pair[0],
            &left_name,
            name_width,
            now_ms,
            show_countdown,
            mode,
        );
        f.buffer_mut().set_line(left_x, y, &left_line, col_width);

        if let Some(right) = pair.get(1) {
            let right_name = display_name(right, &total_counts, name_width);
            let right_line =
                provider_cell(right, &right_name, name_width, now_ms, show_countdown, mode);
            f.buffer_mut()
                .set_line(right_x, y, &right_line, right_width);
        }
    }
}

/// R10.1's redundant signal: a short marker in the band's otherwise-blank
/// gutter row when the toggle is in weekly mode, blank in session mode.
/// Exists because the per-row swap (`5h` → `wk`) is a single word changing
/// on each of up to 5 rows scattered around the terminal — easy to miss at
/// a glance, per the design's own reasoning — so the toggle also leaves one
/// unmistakable mark in a fixed, otherwise-unused spot. Exact wording is
/// this task's own call (native-quota design §9: left to implementation).
/// Centered across the band's full width.
fn draw_mode_marker(f: &mut Frame, rect: Rect) {
    if rect.width == 0 {
        return;
    }
    let msg = "\u{2014} weekly view \u{2014}"; // "— weekly view —"
    let msg_w = (msg.chars().count() as u16).min(rect.width);
    let x = rect.x + rect.width.saturating_sub(msg_w) / 2;
    f.buffer_mut()
        .set_string(x, rect.y, msg, Style::new().fg(palette::TEXT_DIM));
}

/// Computes the fixed-width account name. A provider with multiple accounts
/// uses a qualified name (`provider/label`) so the provider remains visible
/// when account labels are similar. The data layer normally supplies its
/// account-key fallback as `label`; using `account_key` here as well keeps
/// that contract intact for provider-agnostic callers. A single-account
/// provider continues to show only its provider name.
fn display_name<'a>(
    aq: &'a AccountQuota,
    total_counts: &HashMap<&'a str, usize>,
    name_width: usize,
) -> String {
    let provider = aq.account.provider_id;
    let has_multiple_accounts = total_counts.get(provider).copied().unwrap_or(0) > 1;
    if has_multiple_accounts {
        let label = aq
            .account
            .label
            .as_deref()
            .filter(|l| !l.is_empty())
            .unwrap_or(aq.account.account_key.as_str());
        return qualified_name(provider, label, name_width);
    }
    truncate_ellipsis(provider, name_width - 1)
}

/// Truncates a qualified name without dropping its provider prefix. The
/// returned content stays below `name_width` so the field's padding remains
/// the separator before the selected window label.
fn qualified_name(provider: &str, label: &str, name_width: usize) -> String {
    let max_width = name_width - 1;
    let prefix = format!("{provider}/");
    let prefix_width = prefix.chars().count();
    if prefix_width >= max_width {
        return truncate_ellipsis(&prefix, max_width);
    }
    let label_width = max_width - prefix_width;
    format!("{prefix}{}", truncate_ellipsis(label, label_width))
}

/// `last_success_at` older than [`STALE_AFTER_MS`] relative to `now_ms` —
/// `None` (no successful fetch yet, "no data yet") is never stale:
/// staleness implies "was fresh once," which a row with no successful
/// fetch has never been. This holds regardless of `RowState` (decisions.md,
/// "last_success_at=None guard applies in every RowState, not just
/// Active") — a `Paused` row whose token died before its first fetch, or
/// any `Unusable` row, has `last_success_at == None` for its whole life and
/// must never be dimmed as stale.
fn is_stale(last_success_at: Option<DateTime<Utc>>, now_ms: i64) -> bool {
    match last_success_at {
        None => false,
        Some(t) => now_ms - t.timestamp_millis() > STALE_AFTER_MS,
    }
}

/// One account's provider-identity glyph — drawn only when `state ==
/// RowState::Active` and the account has data (see [`state_glyph`], which
/// takes priority for every other state). Codex: `⌬` (U+232C) in both icon
/// modes; `opencode-go`: existing Nerd glyph in Nerd mode, `◍` (U+25CD) in
/// Plain; claude goes through the existing `palette::harness_glyph`. Any
/// other `provider_id` (a future provider this band doesn't know about yet)
/// draws no glyph rather than guessing one.
fn provider_glyph(provider_id: &str) -> Option<&'static str> {
    match provider_id {
        "codex" => Some("\u{232c}"),
        "opencode-go" => match palette::icon_mode() {
            IconMode::Nerd => palette::harness_glyph("opencode"),
            IconMode::Plain => Some("\u{25cd}"),
        },
        "claude" => palette::harness_glyph("claude"),
        _ => None,
    }
}

/// `Paused`/`CredentialDead`/`Unusable`/`EntitlementMissing` each replace
/// the row's provider-identity glyph with their own fixed-position glyph —
/// no text (native-quota design §6, Render layer: "one fixed-position
/// glyph, no text" — the advisor's ask, since text is the first thing the
/// width-degradation ladder drops, and a band mixing Claude/Codex/
/// opencode-go rows has no one harness name to fall back to). `Active`
/// returns `None`; the caller falls through to [`provider_glyph`] instead.
///
/// Colours: `Paused` reads `TEXT_SECONDARY` — an agent action may still
/// clear it, nothing urgent. `CredentialDead`/`Unusable` read `RED` — a
/// human has to act by hand, and neither ever self-heals. `EntitlementMissing`
/// reads the waiting-amber `STATUS_NEEDS_YOU` — actionable (a subscription),
/// not a broken credential.
///
/// Exact glyphs are this task's own call (contract: left to
/// implementation, so long as the four are mutually distinguishable and
/// fixed-position): `‖` (pause bars) for `Paused`, `✕` (a dead cross) for
/// `CredentialDead`, `∅` (empty set — never had anything to give) for
/// `Unusable`, `$` (a subscription) for `EntitlementMissing`. All four are
/// single-width, ASCII-adjacent symbols so they don't collide with the
/// two-cell-wide glyphs some terminals render for emoji-range codepoints.
fn state_glyph(state: &RowState) -> Option<(&'static str, Color)> {
    match state {
        RowState::Active => None,
        RowState::Paused { .. } => Some(("\u{2016}", palette::TEXT_SECONDARY)),
        RowState::CredentialDead { .. } => Some(("\u{2715}", RED)),
        RowState::Unusable(_) => Some(("\u{2205}", RED)),
        RowState::EntitlementMissing { .. } => Some(("$", palette::STATUS_NEEDS_YOU)),
    }
}

/// How many points `pct` must clear the pace line (`elapsed * 100`)
/// before pace-based amber kicks in. A provider a little ahead of a
/// perfectly even burn isn't worth flagging — only one burning noticeably
/// faster than the clock is.
const PACE_AMBER_MARGIN: f32 = 15.0;

/// The fill/percent color for a used-percent value. 90 and up is always
/// the blocked red (`#f7768e`) — that's about to hit the ceiling regardless
/// of pace, so pace doesn't get a say. Below that, when `elapsed` (this
/// window's position in its own period, from [`elapsed_fraction`]) is
/// known, amber (`palette::STATUS_NEEDS_YOU`) means burning faster than the
/// clock: use is more than [`PACE_AMBER_MARGIN`] points ahead of where a
/// perfectly even burn would put it (`elapsed * 100`). Otherwise
/// `TEXT_SECONDARY`. When `elapsed` isn't known (no reset time, or no
/// `period_seconds` in the payload), pace can't be judged, so this falls
/// back to the original percent-only rule: amber at 70 and up,
/// `TEXT_SECONDARY` under it.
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
/// applied to the hours component). Already past (`resets_at_ms <=
/// now_ms`) shows `now`. `None` (the window has no reset time) shows `—`.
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

/// One account's full cell: a glyph (either the row's own [`state_glyph`]
/// for a non-`Active` state, or its [`provider_glyph`] when `Active`),
/// padded name, and the single window `mode` selects. `display` is the
/// already-numbered name (`display_name`'s output) — this function only
/// appends the stale suffix, it doesn't do the first-seen numbering
/// itself.
///
/// `no_data_yet` (`last_success_at.is_none()`) suppresses stale dimming and
/// the countdown/percent regardless of `state` — see [`is_stale`] and
/// [`window_spans`]. For an `Active` row this is the "no data yet" display
/// state (label shown, no glyph, empty bar); for any other state the row
/// still shows its own [`state_glyph`], just with an empty bar and no
/// countdown, since there's never been a successful fetch to show numbers
/// from.
fn provider_cell(
    aq: &AccountQuota,
    display: &str,
    name_width: usize,
    now_ms: i64,
    show_countdown: bool,
    mode: WindowMode,
) -> Line<'static> {
    let no_data_yet = aq.last_success_at.is_none();
    let stale = is_stale(aq.last_success_at, now_ms);
    let session_quota_over = mode == WindowMode::Session
        && weekly_window_unavailable(aq.windows.get(&WindowKind::Weekly), now_ms, no_data_yet);
    let name_color = if stale {
        palette::TEXT_DIM
    } else {
        palette::TEXT_PRIMARY
    };

    let mut spans: Vec<Span<'static>> = Vec::new();
    match state_glyph(&aq.state) {
        Some((glyph, color)) => {
            let color = if stale { palette::TEXT_DIM } else { color };
            spans.push(Span::styled(format!("{glyph} "), Style::new().fg(color)));
        }
        None => {
            // Active. A brand-new account with no successful fetch yet
            // ("no data yet") shows no glyph at all (design §6) — not even
            // its own provider's identity glyph — but the two-column slot
            // still gets padded with blanks so the name field starts at
            // the same x on every row regardless of which branch fired.
            if no_data_yet {
                spans.push(Span::raw("  "));
            } else if let Some(glyph) = provider_glyph(aq.account.provider_id) {
                let glyph_color = if stale {
                    palette::TEXT_DIM
                } else {
                    palette::TEXT_SECONDARY
                };
                spans.push(Span::styled(
                    format!("{glyph} "),
                    Style::new().fg(glyph_color),
                ));
            }
        }
    }

    let mut name_text = display.to_string();
    if stale {
        name_text.push_str(" stale");
    }
    spans.push(Span::styled(
        format!("{name_text:<name_width$}"),
        Style::new().fg(name_color),
    ));

    let window = aq.windows.get(&mode.kind());
    spans.extend(window_spans(
        mode.label(),
        window,
        now_ms,
        show_countdown,
        stale,
        no_data_yet,
        session_quota_over,
    ));
    Line::from(spans)
}

/// The status field's fixed width — long enough for every value
/// [`format_countdown`] produces in practice (`4d19h` is 5 characters) and
/// for the `quota over` session cue. Left-aligned into this width so the field's
/// total span (` \u{b7} ` + this width, 3 + [`STATUS_WIDTH`] = 11
/// characters) stays constant whether a countdown is shown or blanked out
/// (see [`window_spans`]'s `no_data_yet` branch).
const STATUS_WIDTH: usize = 10;

/// A successful snapshot with no current weekly entitlement means the
/// account cannot use its otherwise-valid session window either. NoDataYet is
/// deliberately excluded: before the first successful fetch, the renderer
/// must not claim either availability or disablement.
fn weekly_window_unavailable(window: Option<&QuotaWindow>, now_ms: i64, no_data_yet: bool) -> bool {
    !no_data_yet
        && (window.is_none()
            || window.is_some_and(|weekly| {
                weekly.status == QuotaWindowStatus::RateLimited
                    || weekly.used_percent >= 100.0
                    || weekly
                        .resets_at
                        .is_some_and(|resets| resets.timestamp_millis() <= now_ms)
            }))
}

/// How far into a window's own period `now` sits, as a fraction from
/// `0.0` (the period just started) to `1.0` (it's due to reset) —
/// `pct`'s pace line for [`fill_color`] to compare against — or `None`
/// when there isn't enough information to compute it. Needs both a reset
/// time and a positive period; either missing means pace can't be judged
/// at all, not that it's zero.
///
/// The window started at `resets_at_ms - period_ms` and ends at
/// `resets_at_ms`, so this is `now`'s position in that span, clamped to
/// `0.0..=1.0` — a `now` outside the window still produces a legal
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

/// The same fixed-width bar with an optional `◆` marking the even-pace
/// position. The marker replaces the cell at that position rather than
/// adding a cell, so the account column's width never changes.
fn bar_spans_with_pace(
    fill: usize,
    color: Color,
    pace_marker: Option<usize>,
) -> Vec<Span<'static>> {
    let Some(marker) = pace_marker.filter(|&index| index < BAR_CELLS) else {
        return bar_spans(fill, color);
    };

    let mut spans = Vec::new();
    for index in 0..BAR_CELLS {
        if index == marker {
            spans.push(Span::styled(
                "\u{25c6}", // ◆ — pace reference position
                Style::new().fg(palette::TEXT_PRIMARY),
            ));
        } else if index < fill {
            spans.push(Span::styled("\u{2501}", Style::new().fg(color)));
        } else {
            spans.push(Span::styled("\u{2500}", Style::new().fg(palette::TEXT_DIM)));
        }
    }
    spans
}

/// Maps the window's even-pace fraction to a cell in the fixed bar. Using
/// the same rounding as the actual fill keeps the marker on the boundary a
/// reader would expect; 100% is capped at the final cell because the marker
/// replaces a cell rather than sitting after the bar.
fn pace_marker_index(elapsed: Option<f32>) -> Option<usize> {
    elapsed.map(|fraction| fill_count(fraction.clamp(0.0, 1.0) * 100.0).min(BAR_CELLS - 1))
}

/// A quota-over session track keeps the 13-cell grid but puts a centered cross
/// over the dim bar, so an unusable quota reads visually before the status
/// text is parsed.
fn quota_over_bar_spans() -> Vec<Span<'static>> {
    let cross_at = BAR_CELLS / 2;
    vec![
        Span::styled(
            "\u{2500}".repeat(cross_at),
            Style::new().fg(palette::TEXT_DIM),
        ),
        Span::styled("\u{2715}", Style::new().fg(RED)),
        Span::styled(
            "\u{2500}".repeat(BAR_CELLS - cross_at - 1),
            Style::new().fg(palette::TEXT_DIM),
        ),
    ]
}

/// One account's single window bar (`5h` or `wk`, per [`WindowMode`]):
/// label, one space, the 13-cell bar (see [`bar_spans`]), one space,
/// percent right-aligned in 4, and (`show_countdown`) ` · ` plus the reset
/// countdown, left-aligned in [`STATUS_WIDTH`]. After a successful
/// snapshot, a missing window draws as an empty bar with `n/a`, and a window
/// whose reset has passed draws as an empty bar with `ended`; both suppress
/// the percent. In session mode, `quota_over` additionally suppresses the
/// session value when the account's weekly entitlement is unavailable and
/// crosses the bar. A future or absent reset keeps the normal output unless
/// the provider reports rate limiting or the window is already full.
///
/// `no_data_yet` (from [`provider_cell`]) blanks the percent field (4
/// spaces, no `%`) and the whole status span (11 spaces) —
/// "no countdown" per the design, not a placeholder dash — while keeping
/// every field's *width* identical to the normal case, so a `wk`/`5h` bar
/// that follows in the same row (there is none today, single-bar-per-row,
/// but the next account's own cell starts at a fixed `x` regardless) never
/// shifts. The bar itself still draws, at 0 fill, the same as any other
/// "no percent" case.
///
/// Label and countdown text read `TEXT_SECONDARY` when fresh; a stale cell
/// dims everything, labels and countdown included, to `TEXT_DIM`. The
/// ` · ` separator itself stays dim in both cases; it's punctuation, not a
/// value.
fn window_spans(
    label: &str,
    window: Option<&QuotaWindow>,
    now_ms: i64,
    show_countdown: bool,
    stale: bool,
    no_data_yet: bool,
    quota_over: bool,
) -> Vec<Span<'static>> {
    let pct = window.map(|w| w.used_percent).unwrap_or(0.0);
    let resets_at_ms = window
        .and_then(|w| w.resets_at)
        .map(|dt| dt.timestamp_millis());
    let period_seconds = window.map(|w| w.period_seconds as i64).filter(|&p| p > 0);
    let elapsed = elapsed_fraction(resets_at_ms, period_seconds, now_ms);
    let missing = !no_data_yet && window.is_none();
    let ended = !no_data_yet && resets_at_ms.is_some_and(|resets| resets <= now_ms);
    let unavailable = quota_over || missing || ended;
    let status = if quota_over {
        Some("quota over")
    } else if missing {
        Some("n/a")
    } else if ended {
        Some("ended")
    } else {
        None
    };
    let fill = if no_data_yet || unavailable {
        0
    } else {
        fill_count(pct)
    };
    let color = if stale || quota_over {
        palette::TEXT_DIM
    } else {
        fill_color(pct, elapsed)
    };
    let pace_marker = if stale || no_data_yet || unavailable {
        None
    } else {
        pace_marker_index(elapsed)
    };
    let text_color = if stale {
        palette::TEXT_DIM
    } else if quota_over {
        RED
    } else {
        palette::TEXT_SECONDARY
    };

    let mut spans = vec![Span::styled(
        format!("{label} "),
        Style::new().fg(text_color),
    )];
    if quota_over {
        spans.extend(quota_over_bar_spans());
    } else {
        spans.extend(bar_spans_with_pace(fill, color, pace_marker));
    }
    spans.push(Span::raw(" "));
    let percent_text = if no_data_yet || unavailable {
        " ".repeat(4)
    } else {
        format!("{:>4}", format!("{}%", pct.round() as i64))
    };
    spans.push(Span::styled(percent_text, Style::new().fg(color)));
    if show_countdown {
        if no_data_yet {
            spans.push(Span::raw(" ".repeat(3 + STATUS_WIDTH)));
        } else if let Some(status) = status {
            spans.push(Span::styled(" \u{b7} ", Style::new().fg(palette::TEXT_DIM)));
            spans.push(Span::styled(
                format!("{status:<STATUS_WIDTH$}"),
                Style::new().fg(text_color),
            ));
        } else {
            spans.push(Span::styled(" \u{b7} ", Style::new().fg(palette::TEXT_DIM)));
            spans.push(Span::styled(
                format!("{:<STATUS_WIDTH$}", format_countdown(resets_at_ms, now_ms)),
                Style::new().fg(text_color),
            ));
        }
    }
    spans
}

#[cfg(test)]
#[path = "quota_band_tests.rs"]
mod tests;
