//! One session block's content — `tasks/2026-09-06-dashboard-ux-redesign
//! .design.md`, "Chosen direction" -> "Session block". Pure text/style
//! assembly plus the final `Buffer` write; [`render`] is the only entry
//! point, called once per tile by `frame::draw_region`.
//!
//! Re-wraps assistant text from scratch on every call rather than
//! memoizing per-session (the retired v1 tile ladder's `WrapCache` did
//! this) — a small standalone word-wrapper lives below instead. Flagged
//! as a known cost, not yet measured against this render path's real
//! frame budget.
//!
//! Session blocks only ever render `State::Running`, `State::Stale` (a
//! `Running` badge whose lease expired unconfirmed — `tasks/2026-09-10-
//! liveness-lease/PLAN.md` follow-up — still tiled, unlike `Idle`), a
//! "waiting" bucket (`State::Question`/`State::NeedsYou` collapsed
//! together), or `State::Permission`'s own bucket (distinct color/glyph/
//! word, `visuals.md` R6.7's permission sub-state — see `Bucket` below):
//! `State::Idle` never reaches here, because `layout::build_region` already
//! excludes idle sessions from tiling (they fold into the frame border's
//! `+N` instead), and `view::build_projects` already drops idle *subagents*
//! from a parent's `subs` list. `resolve_bucket` below still matches on the
//! full `State` enum rather than special-casing that away, so a future
//! state-model change fails loudly here (a new arm to add) instead of
//! silently mis-coloring a state nobody anticipated.

use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::Frame;

use crate::mosaic::palette::{self, Verb};
use crate::mosaic::text::truncate_ellipsis;
use crate::mosaic::view::{SessionView, State, SubagentView};

/// Age under which a state glyph/word renders bold (design: "Bold when
/// fresh (under 5 min)").
const FRESH_SECS: u64 = 5 * 60;

/// Inner width at/above which the title row's harness-name tag
/// (`palette::harness_label`) joins the glyph — below this the tag costs
/// up to 9 columns it doesn't have, so from 30 up to here the glyph (if
/// any) stands alone.
const HARNESS_LABEL_MIN_WIDTH: usize = 40;

pub(super) struct BlockReport {
    pub blocks_rendered: Vec<&'static str>,
    pub blank_rows_left: usize,
    pub regime: &'static str,
}

/// The three buckets a rendered session block ever shows (see module doc for
/// why `State::Idle` never reaches this function). `Permission` is its own
/// bucket — the permission sub-state's distinct color/glyph/word landed
/// 2026-09-07 from the visual spike (`palette::STATUS_PERMISSION`,
/// `palette::permission_glyph`) — rather than folding into `Waiting` like
/// `Question` does, because a permission prompt is a harness-reported fact,
/// not a text heuristic, and gets its own look (`visuals.md` R6.7).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Bucket {
    Waiting,
    Running,
    Permission,
    /// An unavailable current-turn observation. It remains tiled and is
    /// deliberately distinct from both `Running` and `Idle`.
    Unknown,
    /// A `Running` badge whose per-session liveness lease expired with no
    /// honest close evidence (`view::State::Stale`'s own doc comment) — the
    /// one bucket in this enum whose state does reach this function, unlike
    /// `State::Idle` (see the module doc): `layout::build_region`'s tiling
    /// filters only ever exclude `State::Idle`, never `State::Stale`.
    Stale,
}
fn resolve_bucket(state: State) -> Bucket {
    match state {
        State::Question | State::NeedsYou => Bucket::Waiting,
        State::Permission => Bucket::Permission,
        State::Running => Bucket::Running,
        State::Unknown => Bucket::Unknown,
        State::Stale => Bucket::Stale,
        State::Idle => {
            // FALLBACK-OK: unreachable under the current call graph (see
            // module doc) — `layout::build_region` never tiles an idle
            // top-level session, and `view::build_projects` never puts an
            // idle session in a `subs` list. Waiting rather than panicking
            // so a future relaxation of either filter degrades to "shown
            // as waiting" for one frame instead of crashing the dashboard.
            Bucket::Waiting
        }
    }
}

fn bucket_color(bucket: Bucket) -> ratatui::style::Color {
    match bucket {
        Bucket::Waiting => palette::STATUS_NEEDS_YOU,
        Bucket::Running => palette::STATUS_RUNNING,
        Bucket::Permission => palette::STATUS_PERMISSION,
        Bucket::Unknown => palette::TEXT_DIM,
        Bucket::Stale => palette::STATUS_STALE,
    }
}

/// Draws the state stripe glyph (`▌`) in column `x`, one per row from
/// `y` through `y + h - 1`. `x` is always `origin_x - 1` — the plate's own
/// left inset column (`layout.md` R5.3: `wi = outer − 2`, one inset column
/// on each side) — never a column inside `[origin_x, origin_x + wi)`, so
/// this never shifts or overwrites the tree-connector/content columns
/// `render` draws separately.
///
/// `scan`, when `Some`, animates the stripe as a Knight-Rider bounce (a
/// bright head sweeping down and back up with a comet tail) instead of a
/// flat fill — only the Waiting bucket passes it; Running/Permission pass
/// `None` for a flat `color`. Selection no longer affects the stripe (it
/// moved onto the title bar), so a selected waiting tile still scans.
fn draw_stripe(
    f: &mut Frame,
    x: u16,
    y: u16,
    h: u16,
    color: ratatui::style::Color,
    scan: Option<u64>,
) {
    for row in 0..h {
        let style = match scan {
            Some(ms) => Style::new().fg(palette::waiting_stripe_color(scan_intensity(row, h, ms))),
            None => Style::new().fg(color),
        };
        f.buffer_mut().set_string(x, y + row, "\u{258c}", style);
    }
}

/// Knight-Rider bounce intensity for stripe `row` of `h` at animation clock
/// `ms` (wall-clock milliseconds). A single bright head sweeps from the top
/// row to the bottom and back on an [`SCAN_PERIOD_MS`] cycle, with a comet
/// tail fading behind it over [`SCAN_TAIL`] rows and a short glow ahead;
/// every row keeps a [`SCAN_FLOOR`] minimum so the whole stripe stays a
/// visible full-height border. Returned in `0.0..=1.0` for
/// [`palette::waiting_stripe_color`].
fn scan_intensity(row: u16, h: u16, ms: u64) -> f64 {
    if h <= 1 {
        return 1.0;
    }
    let span = (h - 1) as f64;
    // Triangle wave over the period: 0 -> 1 (head descends) -> 0 (ascends).
    let cycle = (ms % SCAN_PERIOD_MS) as f64 / SCAN_PERIOD_MS as f64;
    let (head, descending) = if cycle < 0.5 {
        (cycle * 2.0, true)
    } else {
        ((1.0 - cycle) * 2.0, false)
    };
    let head_row = head * span;
    let dir = if descending { 1.0 } else { -1.0 };
    // `along` > 0 is ahead of the head's travel, <= 0 is the trailing tail.
    let along = (row as f64 - head_row) * dir;
    let v = if along <= 0.0 {
        1.0 - (-along) / SCAN_TAIL
    } else {
        1.0 - along / SCAN_LEAD
    };
    v.max(SCAN_FLOOR)
}

/// One full down-and-back sweep of the waiting-stripe scan head, in
/// milliseconds. Slow enough to read as a deliberate scan rather than a
/// flicker at the loop's animated redraw rate (`shell::app`'s fast poll
/// while a waiting tile is on screen).
const SCAN_PERIOD_MS: u64 = 1800;
/// Rows the comet tail fades over behind the head.
const SCAN_TAIL: f64 = 6.0;
/// Rows the faint glow reaches ahead of the head.
const SCAN_LEAD: f64 = 1.3;
/// Minimum intensity anywhere on the stripe — keeps it a continuous,
/// full-height amber border even where the head isn't.
const SCAN_FLOOR: f64 = 0.14;

/// Joins a state glyph with its elapsed-time string, omitting the trailing
/// space when `age` is empty (R4's display-honesty requirement: a
/// `FirstObservedOpen`-basis session's `age` is withheld, not qualified —
/// `mosaic::view::session_view`'s own doc comment explains why).
fn glyph_and_age(glyph: &str, age: &str) -> String {
    if age.is_empty() {
        glyph.to_string()
    } else {
        format!("{glyph} {age}")
    }
}

fn bucket_word(bucket: Bucket) -> &'static str {
    match bucket {
        Bucket::Waiting => "waiting",
        Bucket::Running => "running",
        Bucket::Permission => "permission",
        Bucket::Unknown => "unknown",
        Bucket::Stale => "stale",
    }
}

/// Waiting's glyph is `●` in both icon modes and Running's is the braille
/// spinner in both modes (design's "Chosen direction" section). Permission's
/// glyph (Ajeesh's 2026-09-07 pick) is the Nerd Font lock, with a `!`
/// fallback in Plain mode — see `palette::permission_glyph`.
fn bucket_glyph(bucket: Bucket, tick: usize) -> &'static str {
    match bucket {
        Bucket::Waiting => "●",
        Bucket::Running => palette::running_glyph(tick),
        Bucket::Permission => palette::permission_glyph(),
        Bucket::Unknown => "?",
        // Static, not animated (unlike Running's spinner): a stale badge is
        // deliberately not "in motion" — nothing is confirmed happening.
        Bucket::Stale => "?",
    }
}

/// Strips `**`/backtick markdown markers, a leading `#` heading marker,
/// and `-`/`*` list markers (replaced with `·`), then collapses runs of
/// blank lines to one (design's "Text hygiene" rule, applied to this render path's
/// body/title/`you:` rows). Line-oriented rather than a single
/// regex/scan, since "leading #" and "collapse blank lines" are both
/// per-line/between-line rules.
pub(super) fn strip_markdown(text: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut prev_blank = false;
    for raw in text.split('\n') {
        let mut line = raw.replace("**", "").replace('`', "");
        let heading_stripped = line.trim_start_matches('#');
        if heading_stripped.len() != line.len() {
            line = heading_stripped.trim_start().to_string();
        }
        if let Some(rest) = line.strip_prefix("- ") {
            line = format!("· {rest}");
        } else if let Some(rest) = line.strip_prefix("* ") {
            line = format!("· {rest}");
        }
        let blank = line.trim().is_empty();
        if blank && prev_blank {
            continue;
        }
        prev_blank = blank;
        out.push(line);
    }
    out.join("\n")
}

/// Design's "Title fallback": `wire_title` (`s.title`, already `unwrap_or_
/// default()`ed by `view::session_view`) when present; otherwise the first
/// line of the last user prompt, markdown stripped; only when both are
/// empty does the nickname stand in. The nickname always stays on the
/// handle row too, regardless of which branch fills this one.
fn resolve_title_text(s: &SessionView) -> String {
    if !s.title.is_empty() {
        return strip_markdown(&s.title).replace('\n', " ");
    }
    if !s.user_prompt.is_empty() {
        let first_line = strip_markdown(&s.user_prompt)
            .lines()
            .next()
            .unwrap_or("")
            .trim()
            .to_string();
        if !first_line.is_empty() {
            return first_line;
        }
    }
    s.nick.clone()
}

fn wrap(text: &str, w: usize) -> Vec<String> {
    if w == 0 {
        return vec![];
    }
    let mut lines: Vec<String> = vec![];
    let mut cur = String::new();
    for word in text.split_whitespace() {
        let mut remaining = word.to_string();
        loop {
            let rem_chars: Vec<char> = remaining.chars().collect();
            if rem_chars.is_empty() {
                break;
            }
            if cur.is_empty() {
                if rem_chars.len() <= w {
                    cur = remaining;
                    break;
                }
                lines.push(rem_chars[..w].iter().collect());
                remaining = rem_chars[w..].iter().collect();
                continue;
            }
            let candidate = cur.chars().count() + 1 + rem_chars.len();
            if candidate <= w {
                cur.push(' ');
                cur.push_str(&remaining);
                break;
            }
            lines.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    lines
}

/// Word-wraps `text` line by line, then keeps only the last `budget` rows —
/// replacing the first kept row with `…` when something was cut — on the
/// rule that the interesting content is at the end.
/// Word-wraps `text` line by line, then keeps only the last `budget` rows —
/// replacing the first kept row with `…` when something was cut — on the
/// rule that the interesting content is at the end. Each returned row also
/// carries whether it belongs to the *last paragraph* — the run of
/// non-blank raw lines after the final blank raw line, or the whole text
/// when there's no blank line at all (2026-09-06, "the body recedes, the
/// ask comes forward": the last paragraph renders `TEXT_PRIMARY`, everything
/// earlier `TEXT_DIM` — see the sole caller in `render`). The paragraph
/// split happens on *raw* lines, before wrapping, so a paragraph that
/// wraps into several rows keeps them all on the same side of the split.
fn wrap_tail(text: &str, w: usize, budget: usize) -> Vec<(String, bool)> {
    if budget == 0 || w == 0 {
        return vec![];
    }
    let raw_lines: Vec<&str> = text.split('\n').collect();
    // Index of the first raw line that belongs to the last paragraph: one
    // past the last blank line, or 0 (the whole text is "last") when there
    // is no blank line.
    let last_para_start = raw_lines
        .iter()
        .rposition(|l| l.trim().is_empty())
        .map_or(0, |i| i + 1);

    let mut all: Vec<(String, bool)> = vec![];
    for (i, raw_line) in raw_lines.iter().enumerate() {
        let is_last_para = i >= last_para_start;
        if raw_line.trim().is_empty() {
            all.push((String::new(), is_last_para));
        } else {
            all.extend(wrap(raw_line, w).into_iter().map(|l| (l, is_last_para)));
        }
    }
    if all.len() <= budget {
        return all;
    }
    let start = all.len() - budget;
    let mut kept = all[start..].to_vec();
    kept[0].0 = "…".to_string();
    kept
}

/// Classifies one action-line's verb prefix into the coarse `Verb` set
/// (`palette::Verb`), and returns the remainder text with a bare-path
/// remainder basename-reduced. Both harnesses' real prefixes
/// (`claude/action_line.rs`'s `editing`/`reading`/`searching`/
/// `delegating`/`running`, `opencode/action_line.rs`'s `editing`/`running`
/// plus its prefix-less raw shell text) and the mosaic fixtures'
/// `read`/`grep`/`shell`/`write` vocabulary all match one of the six
/// substrings below. `delegating` (Claude's subagent-spawn verb) matches
/// none of them and falls to `Other` — spawning a subagent isn't edit,
/// read, search, shell, or fetch.
pub(super) fn parse_action(text: &str) -> (Verb, String) {
    match text.split_once(": ") {
        Some((prefix, rest)) => (classify_verb(prefix), reduce_remainder(rest)),
        // opencode's `shell` tool renders its action line as the bare,
        // prefix-less command text (`opencode/action_line.rs`'s
        // `render_action_line`, `"shell" => collapse_newlines(command)`) —
        // the only real-world case with no `verb: ` prefix at all.
        None => (Verb::Shell, reduce_remainder(text)),
    }
}

fn classify_verb(prefix: &str) -> Verb {
    let p = prefix.trim().to_ascii_lowercase();
    if p.contains("edit") || p.contains("writ") {
        Verb::Edit
    } else if p.contains("read") {
        Verb::Read
    } else if p.contains("search") || p.contains("grep") {
        Verb::Search
    } else if p.contains("fetch") || p.contains("web") {
        Verb::Fetch
    } else if p.contains("shell") || p.contains("run") {
        Verb::Shell
    } else {
        Verb::Other
    }
}

/// A bare path (no spaces, at least one `/`) is reduced to its basename;
/// anything else (a shell command, a search pattern, a free-text
/// description) passes through unchanged — `crate::text::basename` is
/// already what both adapters use to shorten a real file path, so this
/// reuses it rather than re-implementing path-splitting.
fn reduce_remainder(s: &str) -> String {
    let trimmed = s.trim();
    if !trimmed.is_empty() && !trimmed.contains(' ') && trimmed.contains('/') {
        crate::text::basename(trimmed).to_string()
    } else {
        trimmed.to_string()
    }
}

fn dim(text: impl Into<String>) -> Span<'static> {
    Span::styled(text.into(), Style::new().fg(palette::TEXT_DIM))
}

fn secondary(text: impl Into<String>) -> Span<'static> {
    Span::styled(text.into(), Style::new().fg(palette::TEXT_SECONDARY))
}

/// One hanging row before its `├`/`└`/continuation-indent prefix is
/// decided. `kind` drives that decision: consecutive `"body"` entries are
/// one wrapped logical row (continuation lines, no repeated connector);
/// every other kind is always exactly one row.
struct Hanging {
    line: Line<'static>,
    kind: &'static str,
}

/// Renders one session block into the tile content area starting at
/// `(origin_x, origin_y)`, `wi` columns wide (already the tile's *inner*
/// width — callers pass the same `plate.width.saturating_sub(2)` margin
/// `frame`'s region border needs to stay clear of tile content, see that
/// module's doc comment) and `h` rows tall.
///
/// Row budget, in priority order (design's per-row table plus "drop from
/// the bottom when short"): title (always drawn, never dropped) -> handle
/// -> the state's own body (assistant text for waiting, current action +
/// recent actions for running) -> subagents -> `you:`. Each stage only
/// spends budget the previous stages left over; a tile too short for a
/// stage simply never gets one, never a truncated fragment of it.
#[allow(clippy::too_many_arguments)]
pub(super) fn render(
    f: &mut Frame,
    s: &SessionView,
    origin_x: u16,
    origin_y: u16,
    wi: u16,
    h: u16,
    stripe_h: u16,
    tick: usize,
    selected: bool,
    scan_ms: u64,
) -> BlockReport {
    if wi == 0 || h == 0 {
        return BlockReport {
            blocks_rendered: vec![],
            blank_rows_left: 0,
            regime: "dropped",
        };
    }
    let wiu = wi as usize;
    let bucket = resolve_bucket(s.state);
    let fresh = s.age_secs < FRESH_SECS;

    // State stripe: every regime below draws its own content starting at
    // `origin_x`; this draws into the inset column immediately to its
    // left (`origin_x - 1`), before any regime branch below runs. Drawn to
    // `stripe_h` rows, not the content height `h`: the stripe lives in the
    // inset column, left of all text, so it can safely reach the tile
    // plate's last row (the box's last interior row) even though `h` is one
    // shorter to keep text off the region's bottom-border row. `frame::
    // draw_tile` passes `plate.height` here so the stripe reaches the box
    // bottom on every region (H1 fix, 2026-09-08). Omitted below `wiu < 3`
    // — layout.md R5.3's "colour only" regime at that width already paints
    // the whole cell, so there is no content column left of which to place
    // a distinct stripe. Omitted when `origin_x == 0` too — no inset column
    // reserved to its left, a degenerate caller rather than the real
    // `frame::draw_tile` (which always passes `plate.x + 1`).
    if wiu >= 3 {
        if let Some(stripe_x) = origin_x.checked_sub(1) {
            // The stripe always shows state: a Waiting tile scans
            // (Knight-Rider bounce), Running/Permission stay flat. Selection
            // no longer touches the stripe — it moved onto the title bar
            // (see the title-row background below), so a selected waiting
            // tile keeps scanning.
            let scan = (bucket == Bucket::Waiting).then_some(scan_ms);
            draw_stripe(f, stripe_x, origin_y, stripe_h, bucket_color(bucket), scan);
        }
    }

    // Minimal regime (design: "if inner width < 12 show glyph+age then
    // nickname") overrides everything else, including the height-based
    // "title + handle only" rule below — there isn't room for a title at
    // this width at all.
    if wiu < 12 {
        let glyph_age = glyph_and_age(bucket_glyph(bucket, tick), &s.age);
        let mut style = Style::new().fg(bucket_color(bucket));
        if fresh {
            style = style.add_modifier(Modifier::BOLD);
        }
        let mut lines = vec![Line::from(Span::styled(
            truncate_ellipsis(&glyph_age, wiu),
            style,
        ))];
        let mut blocks_rendered = vec!["title"];
        if h > 1 {
            lines.push(Line::from(secondary(truncate_ellipsis(&s.nick, wiu))));
            blocks_rendered.push("handle");
        }
        draw_lines(f, origin_x, origin_y, wi, h, &lines);
        if selected {
            highlight_title_bg(f, origin_x, origin_y, wi);
        }
        return BlockReport {
            blocks_rendered,
            blank_rows_left: (h as usize).saturating_sub(lines.len()),
            regime: "minimal",
        };
    }

    let narrow = wiu < 30; // design: below this, no harness icon/tag at all — state block also drops to glyph+age only.

    // ---- title row ----
    // Design ("Title fallback"): wire_title first; when a harness has none
    // (Claude today), the first line of the last user prompt, markdown
    // stripped; only when that's also empty does the nickname stand in.
    // The nickname itself always stays on the handle row regardless of
    // which of these three filled the title.
    let title_text = resolve_title_text(s);
    let harness = s.session_id.harness.0;

    // Title row template (2026-09-06 update — design's "Chosen direction"
    // bullet plus the same day's harness-tag follow-up): " <harness icon>
    // <harness label> <title>   <state block>" — one leading space
    // always, then the harness icon (Nerd mode only) and/or a lowercase
    // harness-name tag (`palette::harness_label`, both icon modes — the
    // glyph alone can't tell Claude from OpenCode apart), each followed by
    // a space, then the title. The tag only joins the glyph at `wiu >=
    // HARNESS_LABEL_MIN_WIDTH`; between that and `narrow`'s 30 the glyph
    // (if the harness has one) stands alone, same as before this change.
    // `▸ ` replaces the leading space when this block is selected (design:
    // "a ▸ precedes its harness icon").
    let mut left_spans: Vec<Span<'static>> = Vec::new();
    let mut left_len = 0usize;
    if selected {
        left_spans.push(Span::styled(
            "\u{25b8} ",
            Style::new()
                .fg(palette::ACCENT)
                .add_modifier(Modifier::BOLD),
        ));
        left_len += 2;
    } else {
        left_spans.push(Span::raw(" "));
        left_len += 1;
    }
    if !narrow {
        let icon = palette::harness_glyph(harness);
        let label = if wiu >= HARNESS_LABEL_MIN_WIDTH {
            palette::harness_label(harness)
        } else {
            None
        };
        let tag = match (icon, label) {
            (Some(icon), Some(label)) => Some(format!("{icon} {label} ")),
            (Some(icon), None) => Some(format!("{icon} ")),
            (None, Some(label)) => Some(format!("{label} ")),
            (None, None) => None,
        };
        if let Some(tag) = tag {
            left_len += tag.chars().count();
            left_spans.push(secondary(tag));
        }
    }

    let state_block = if narrow {
        glyph_and_age(bucket_glyph(bucket, tick), &s.age)
    } else if s.age.is_empty() {
        format!("{} {}", bucket_glyph(bucket, tick), bucket_word(bucket))
    } else {
        format!(
            "{} {} {}",
            bucket_glyph(bucket, tick),
            bucket_word(bucket),
            s.age
        )
    };
    let state_len = state_block.chars().count();
    let title_budget = wiu.saturating_sub(left_len + 1 + state_len).max(1);
    let title_shown = truncate_ellipsis(&title_text, title_budget);
    // Design ("Color by status, with restraint"): title text takes the
    // state color for a session that needs the user (Waiting and
    // Permission both) — running and idle titles stay
    // `TEXT_PRIMARY`. 2026-09-06: selection no longer overrides this —
    // selection owns the stripe (and the `▸` above) instead, so a
    // selected tile's title keeps its normal state/primary color.
    let title_color = match bucket {
        // Permission also "needs the user" — same title-color treatment as
        // Waiting.
        Bucket::Waiting | Bucket::Permission => bucket_color(bucket),
        Bucket::Running => palette::TEXT_PRIMARY,
        Bucket::Unknown | Bucket::Stale => bucket_color(bucket),
    };
    left_len += title_shown.chars().count();
    left_spans.push(Span::styled(
        title_shown,
        Style::new().fg(title_color).add_modifier(Modifier::BOLD),
    ));
    let pad = wiu.saturating_sub(left_len + state_len);
    if pad > 0 {
        left_spans.push(Span::raw(" ".repeat(pad)));
    }
    let mut state_style = Style::new().fg(bucket_color(bucket));
    if fresh {
        state_style = state_style.add_modifier(Modifier::BOLD);
    }
    left_spans.push(Span::styled(state_block, state_style));

    let mut lines: Vec<Line<'static>> = vec![Line::from(left_spans)];

    // Design: "if height <= 3 show title row + handle row only."
    if h <= 3 {
        let mut blocks_rendered: Vec<&'static str> = vec!["title"];
        if h >= 2 {
            let handle = prefixed_line(handle_line(s, wiu.saturating_sub(2)), false, true);
            lines.push(handle);
            blocks_rendered.push("handle");
        }
        draw_lines(f, origin_x, origin_y, wi, h, &lines);
        if selected {
            highlight_title_bg(f, origin_x, origin_y, wi);
        }
        return BlockReport {
            blocks_rendered,
            blank_rows_left: (h as usize).saturating_sub(lines.len()),
            regime: "compact",
        };
    }

    let hanging_budget = (h - 1) as usize;
    let mut hanging: Vec<Hanging> = Vec::new();
    let mut remaining = hanging_budget;

    if remaining > 0 {
        hanging.push(Hanging {
            line: handle_line(s, wiu.saturating_sub(2)),
            kind: "handle",
        });
        remaining -= 1;
    }

    match bucket {
        Bucket::Unknown => {
            if remaining > 0 {
                hanging.push(Hanging {
                    line: Line::from(vec![dim("current turn unavailable")]),
                    kind: "unknown-notice",
                });
                remaining -= 1;
            }
        }
        Bucket::Stale => {
            if remaining > 0 {
                let stale_text = if s.age.is_empty() {
                    "stale".to_string()
                } else {
                    format!("stale for {}", s.age)
                };
                let line = Line::from(vec![dim(stale_text)]);
                hanging.push(Hanging {
                    line,
                    kind: "stale-notice",
                });
                remaining -= 1;
            }
        }
        Bucket::Running => {
            if remaining > 0 {
                if let Some(action) = &s.action {
                    let (verb, obj) = parse_action(action);
                    let line = Line::from(vec![
                        secondary(format!("{} ", palette::verb_glyph(verb))),
                        Span::styled(obj, Style::new().fg(palette::TEXT_PRIMARY)),
                    ]);
                    hanging.push(Hanging {
                        line,
                        kind: "action",
                    });
                    remaining -= 1;
                }
            }
            // Newest first (matches the original R5.3 table's "recent |
            // previous actions, newest first" rule); `recent_actions` is
            // stored oldest-first (`snapshot.rs`'s doc comment).
            if remaining > 0 {
                let take = remaining.min(s.recent.len());
                for r in s.recent.iter().rev().take(take) {
                    let (verb, obj) = parse_action(r);
                    let line = Line::from(vec![
                        dim(format!("{} ", palette::verb_glyph(verb))),
                        dim(obj),
                    ]);
                    hanging.push(Hanging {
                        line,
                        kind: "recent",
                    });
                }
                remaining -= take;
            }
        }
        // Permission's body content reuses Waiting's exactly:
        // `final_assistant_text` carries the "allow: X"/
        // notification text the same way a plain question's does.
        Bucket::Waiting | Bucket::Permission => {
            if remaining > 0 {
                let stripped = strip_markdown(&s.assistant_text);
                let body_w = wiu.saturating_sub(2).max(1);
                let wrapped = wrap_tail(&stripped, body_w, remaining);
                let count = wrapped.len();
                // 2026-09-06 "body recedes, ask comes forward": the last
                // paragraph (what the session is actually asking) renders
                // `TEXT_PRIMARY`; every earlier paragraph stays `TEXT_DIM`.
                for (w, is_last_para) in wrapped {
                    let span = if is_last_para {
                        Span::styled(w, Style::new().fg(palette::TEXT_PRIMARY))
                    } else {
                        dim(w)
                    };
                    hanging.push(Hanging {
                        line: Line::from(vec![span]),
                        kind: "body",
                    });
                }
                remaining = remaining.saturating_sub(count);
            }
        }
    }

    // Per-user follow-up on top of the original row table: action rows
    // (the current action plus its recent-actions tail) and subagent rows
    // read as one run of tree-connector lines with nothing to mark where
    // one group ends and the other starts. A single spacer row — just the
    // tree bar, no glyph, no text — between the last action row and the
    // first subagent row gives the eye that boundary. Never inserted with
    // nothing on the other side of it: not when there are no subagents to
    // follow it, and not when the row before it isn't an action row (the
    // Waiting bucket's `body` rows get no spacer — the design only calls
    // this out for actions).
    if !s.subs.is_empty() {
        let last_was_action = matches!(hanging.last().map(|h| h.kind), Some("action" | "recent"));
        let spacer_cost = usize::from(last_was_action);
        if remaining > spacer_cost {
            if last_was_action {
                hanging.push(Hanging {
                    line: Line::default(),
                    kind: "spacer",
                });
                remaining -= 1;
            }
            let taken = remaining.min(s.subs.len());
            for sub in s.subs.iter().take(taken) {
                hanging.push(Hanging {
                    line: subagent_line(sub, tick),
                    kind: "subagent",
                });
            }
            remaining -= taken;
        }
    }

    if remaining > 0 && !s.user_prompt.is_empty() {
        let text = format!("you: {}", strip_markdown(&s.user_prompt).replace('\n', " "));
        hanging.push(Hanging {
            line: Line::from(vec![dim(text)]),
            kind: "you",
        });
    }

    let mut blocks_rendered: Vec<&'static str> = vec!["title"];
    let total = hanging.len();
    let mut prev_kind: &'static str = "";
    for (i, h_row) in hanging.into_iter().enumerate() {
        let is_last = i + 1 == total;
        let is_continuation = h_row.kind == "body" && prev_kind == "body";
        prev_kind = h_row.kind;
        blocks_rendered.push(h_row.kind);
        if h_row.kind == "spacer" {
            // Bare tree bar, no glyph, no text — never the "├"/"└"
            // connector `prefixed_line` would otherwise pick (task B: "the
            // tree bar `├`-style continuation, i.e. `│`... and nothing
            // else"), and never accent-recolored on selection — this row
            // marks a boundary, not a piece of tile content.
            lines.push(Line::from(Span::styled(
                "\u{2502}",
                Style::new().fg(palette::TEXT_DIM),
            )));
            continue;
        }
        lines.push(prefixed_line(h_row.line, is_continuation, is_last));
    }

    draw_lines(f, origin_x, origin_y, wi, h, &lines);
    if selected {
        highlight_title_bg(f, origin_x, origin_y, wi);
    }
    BlockReport {
        blocks_rendered,
        blank_rows_left: (h as usize).saturating_sub(lines.len()),
        regime: "extended",
    }
}

/// The handle row's content (no tree prefix — `prefixed_line`/the compact
/// regime's own inline prefix add that separately): the nickname, then,
/// space budget allowing, the 12-cell activity sparkline right-aligned to
/// end at this row's last column (`tasks/2026-09-06-dashboard-activity-
/// sparkline.design.md` §4, R10/R11). `inner_width` is the row's own
/// content width — the tile's inner width less the 2-column tree prefix
/// every handle row carries, whichever regime draws it. Never truncates
/// the graph: if `nick.len() + 2 + 12` doesn't fit, the graph is omitted
/// entirely and the nickname renders exactly as it always did (R11).
/// Selection never recolors this row (R12) — `secondary`/`palette::
/// spark_glyph`'s own colors are the only ones in play here. Each cell's
/// colour (2026-09-06 follow-up) marks which of the session's own work or
/// its subagents' work made up most of that bucket's changes —
/// `spark_glyph`'s own doc comment has the tie rule.
fn handle_line(s: &SessionView, inner_width: usize) -> Line<'static> {
    let nick_span = secondary(s.nick.clone());
    let nick_len = s.nick.chars().count();
    let buckets = s.activity.len();
    if nick_len + 2 + buckets > inner_width {
        return Line::from(vec![nick_span]);
    }
    let pad = inner_width - nick_len - buckets;
    let mut spans = vec![nick_span, Span::raw(" ".repeat(pad))];
    for &cell in &s.activity {
        let (glyph, color) = palette::spark_glyph(cell);
        spans.push(Span::styled(glyph, Style::new().fg(color)));
    }
    Line::from(spans)
}

/// A running subagent is an actor in its own right (2026-09-06 reversal,
/// `palette::running_glyph`'s doc comment) — same tick, same spinner as
/// the parent tile's own title-row state block, so a screenful of running
/// rows advances in lockstep rather than each on its own clock.
fn subagent_line(sub: &SubagentView, tick: usize) -> Line<'static> {
    let bucket = resolve_bucket(sub.state);
    let glyph = bucket_glyph(bucket, tick);
    let color = bucket_color(bucket);
    let mut spans = vec![
        Span::styled(format!("{glyph} "), Style::new().fg(color)),
        secondary(format!("{} ", sub.nick)),
    ];
    if !sub.action.is_empty() {
        let (verb, obj) = parse_action(&sub.action);
        spans.push(secondary(format!("{} ", palette::verb_glyph(verb))));
        spans.push(secondary(obj));
    }
    Line::from(spans)
}

/// Prepends a `├ ` / `└ ` / two-space continuation-indent to `line`
/// depending on position — the "hanging off `├`/`└`" rule from the
/// design's row table. Connectors always stay `TEXT_DIM`, selected tile or
/// not — 2026-09-06: selection moved onto the left-edge stripe (and the
/// `▸` before the harness icon), so the tree no longer turns orange too.
fn prefixed_line(line: Line<'static>, continuation: bool, is_last: bool) -> Line<'static> {
    let prefix = if continuation {
        "  ".to_string()
    } else if is_last {
        "\u{2514} ".to_string() // └
    } else {
        "\u{251c} ".to_string() // ├
    };
    let mut spans = vec![Span::styled(prefix, Style::new().fg(palette::TEXT_DIM))];
    spans.extend(line.spans);
    Line::from(spans)
}

/// Fills the selected tile's title row (row `y`, `wi` columns from `x`)
/// with [`palette::SELECTION_BG`] — the focus indicator now lives on the
/// title bar, not the left stripe. Patches only the background, so the
/// title text's own (readable) colors, already written by [`draw_lines`],
/// stay put; the stripe column at `x - 1` is left of this rect and keeps
/// its state color / scan.
fn highlight_title_bg(f: &mut Frame, x: u16, y: u16, wi: u16) {
    let area = ratatui::layout::Rect {
        x,
        y,
        width: wi,
        height: 1,
    };
    f.buffer_mut()
        .set_style(area, Style::new().bg(palette::SELECTION_BG));
}

fn draw_lines(f: &mut Frame, x: u16, y: u16, wi: u16, h: u16, lines: &[Line<'static>]) {
    for (i, line) in lines.iter().enumerate() {
        if i as u16 >= h {
            break;
        }
        f.buffer_mut().set_line(x, y + i as u16, line, wi);
    }
}

#[cfg(test)]
#[path = "block_tests.rs"]
mod tests;
