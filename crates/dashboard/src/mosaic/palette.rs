//! Tokyo Night palette and per-state color/glyph mapping — `visuals.md` R6
//! (palette), R6.1/R6.7 (attention-state color/glyph, never area), R5.11
//! (project accent placement).

use std::sync::OnceLock;

use ratatui::style::Color;

/// Selects between real Nerd Font glyphs (default — needs a patched font
/// installed in the terminal) and plain-Unicode fallbacks (safe on any
/// terminal, no font dependency). Set once at startup from a CLI flag/env
/// var (`main.rs`), read on every glyph lookup below. A process-wide
/// `OnceLock` rather than a threaded parameter: unlike session data (which
/// `layout.md` R5.4 requires recomputed fresh every frame, never cached),
/// this is an immutable-for-the-process rendering preference, the same
/// category as the terminal's color support — threading it through every
/// ladder/render function signature would be pure mechanical churn for a
/// value that never changes after startup.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconMode {
    Nerd,
    Plain,
}

static ICON_MODE: OnceLock<IconMode> = OnceLock::new();

/// Called exactly once, before the first frame renders (`main.rs`). A
/// second call is a programming error, not a runtime condition — panics
/// rather than silently ignoring a would-be mode change mid-run.
pub fn set_icon_mode(mode: IconMode) {
    ICON_MODE
        .set(mode)
        .expect("set_icon_mode called more than once");
}

/// Defaults to `Nerd` if `set_icon_mode` was never called (unit tests,
/// and any future caller that doesn't go through `main.rs`).
pub fn icon_mode() -> IconMode {
    *ICON_MODE.get().unwrap_or(&IconMode::Nerd)
}

pub const GUTTER: Color = Color::Rgb(0x16, 0x16, 0x1e);
pub const PLATE: Color = Color::Rgb(0x1a, 0x1b, 0x26);

pub const TEXT_PRIMARY: Color = Color::Rgb(0xc0, 0xca, 0xf5);
pub const TEXT_SECONDARY: Color = Color::Rgb(0xa9, 0xb1, 0xd6);
pub const TEXT_DIM: Color = Color::Rgb(0x56, 0x5f, 0x89);

pub const STATUS_RUNNING: Color = Color::Rgb(0x7a, 0xa2, 0xf7);
pub const STATUS_NEEDS_YOU: Color = Color::Rgb(0xe0, 0xaf, 0x68);
/// `State::Permission`'s tile color — Ajeesh's pick from the 2026-09-07
/// visual spike (`tmp/permission-spike/show.sh`, candidate 3): Tokyo Night
/// red, distinct from STATUS_RUNNING (blue), STATUS_NEEDS_YOU (amber),
/// [`ACCENT`] (orange), and every [`IDENTITY_HUES`] entry — enforced by
/// `palette_tests.rs`'s collision test, not just avoided by hand.
pub const STATUS_PERMISSION: Color = Color::Rgb(0xf7, 0x76, 0x8e);
/// `State::Stale`'s tile color (`tasks/2026-09-10-liveness-lease/PLAN.md`
/// follow-up: surface a lease-expired `Running` badge as its own visible
/// state, not folded into `Idle`). Reuses [`TEXT_DIM`] rather than a new
/// saturated hue: this is a provisional, conservative pick (no dedicated
/// visual spike run for it yet, unlike [`STATUS_PERMISSION`]'s documented
/// 2026-09-07 one — dashboard/CLAUDE.md's own convention for a new visual
/// state) and dim reads as "uncertain/unconfirmed," which is exactly what
/// Stale means: the session may still be running, the harness just stopped
/// confirming it.
pub const STATUS_STALE: Color = TEXT_DIM;

/// The two endpoints of the animated waiting-stripe scan ramp
/// ([`waiting_stripe_color`]). The scan interpolates
/// `WAITING_STRIPE_COLD` -> [`STATUS_NEEDS_YOU`] -> `WAITING_STRIPE_HOT`:
/// cold is a dim amber floor (never the plate background) so the stripe
/// reads as a continuous full-height border even far from the scan head;
/// hot is a pale amber the head brightens to. Both stay on the amber
/// (needs-you) hue — the scan is the *waiting* state made kinetic, not a
/// new color meaning.
pub const WAITING_STRIPE_COLD: Color = Color::Rgb(0x3a, 0x2c, 0x18);
pub const WAITING_STRIPE_HOT: Color = Color::Rgb(0xff, 0xf2, 0xd8);

// ---------------------------------------------------------------------
// `tasks/2026-09-06-dashboard-ux-redesign.design.md`'s "Chosen direction
// (2026-09-06, after two prototype rounds)".
// ---------------------------------------------------------------------

/// The selection accent (`▸`-prefixed harness icon, orange tree
/// connectors/title). Never used for state — state is still
/// `STATUS_RUNNING`/`STATUS_NEEDS_YOU`/`TEXT_DIM` — this is identity of
/// "the thing you have selected," a fourth meaning distinct from project
/// identity or session state.
pub const ACCENT: Color = Color::Rgb(0xff, 0x9e, 0x64);

/// The selected tile's title-row background fill. Selection moved off the
/// left stripe onto the title bar (2026-09-08) so the stripe is free to
/// keep its state color / waiting scan even while selected: the selected
/// tile's whole title row gets this lighter surface behind its existing
/// (readable) title text. Tokyo Night's visual-selection surface — clearly
/// lighter than [`PLATE`], and every title-text color in play
/// ([`TEXT_PRIMARY`], [`STATUS_NEEDS_YOU`], [`STATUS_PERMISSION`],
/// [`TEXT_SECONDARY`]) still reads against it.
pub const SELECTION_BG: Color = Color::Rgb(0x3b, 0x42, 0x61);

/// Project-identity dot hues, cycled by a project's first-appearance
/// index. Never used for state — the redesign deliberately dropped
/// saturated per-project badges everywhere except this one small dot (and
/// the project name it colors) in the frame's title border.
const IDENTITY_HUES: [Color; 4] = [
    Color::Rgb(0xbb, 0x9a, 0xf7), // purple
    Color::Rgb(0x9e, 0xce, 0x6a), // green
    Color::Rgb(0x73, 0xda, 0xca), // teal
    Color::Rgb(0xff, 0x79, 0xc6), // magenta
];

pub fn identity_color(first_appearance_idx: usize) -> Color {
    IDENTITY_HUES[first_appearance_idx % IDENTITY_HUES.len()]
}

/// The Running spinner: braille frames, one per 250ms tick. Used in both
/// icon modes — the design doc's "Chosen direction" section explicitly
/// reverses an earlier quadrant-glyph draft here: braille read thinner
/// than the quadrant glyph once rendered in a real terminal, which is
/// exactly backwards from what the prototype's HTML mockup suggested, so
/// both icon modes use braille rather than a per-mode split.
///
/// Actors move; tallies don't (2026-09-06 rule, reversing an earlier
/// "subagent rows are list entries" split). An actor is a thing doing
/// work right now: a session's own title-row state block (`block::
/// render`'s main title row and its `< 12`-column minimal fallback — both
/// are that same state block at different widths) and each Running
/// subagent row, both driven off the same `tick` so a screenful of
/// running rows advances in lockstep. A tally is a count of actors, not
/// one itself: the header's `N running` count and a frame's top-border
/// running count stay on [`running_static_glyph`] — animating a glyph
/// repeated N times there reads as flicker, not motion with a clear
/// referent.
pub fn running_glyph(tick: usize) -> &'static str {
    const FRAMES: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
    FRAMES[tick % FRAMES.len()]
}

/// Maps a scan `intensity` in `0.0..=1.0` to the animated waiting-stripe
/// color (`block::draw_stripe`'s Knight-Rider bounce). Two linear
/// segments so the bright head stands out: the lower 0.65 ramps
/// [`WAITING_STRIPE_COLD`] -> [`STATUS_NEEDS_YOU`] (the whole faintly-lit
/// stripe up to the base amber), the upper 0.35 ramps amber ->
/// [`WAITING_STRIPE_HOT`] (only the scan head goes pale-hot). `intensity`
/// is clamped, so an out-of-range value degrades to an endpoint rather
/// than a wrapped color.
pub fn waiting_stripe_color(intensity: f64) -> Color {
    fn rgb(c: Color) -> (u8, u8, u8) {
        match c {
            Color::Rgb(r, g, b) => (r, g, b),
            // FALLBACK-OK: every color threaded in here is a `Color::Rgb`
            // const above; a non-Rgb would be a construction error, not a
            // runtime input — mid-amber keeps the stripe readable if one
            // ever slips through instead of panicking mid-frame.
            _ => (0xe0, 0xaf, 0x68),
        }
    }
    fn lerp(a: u8, b: u8, t: f64) -> u8 {
        (a as f64 + (b as f64 - a as f64) * t)
            .round()
            .clamp(0.0, 255.0) as u8
    }
    let t = intensity.clamp(0.0, 1.0);
    let (cold, mid, hot) = (
        rgb(WAITING_STRIPE_COLD),
        rgb(STATUS_NEEDS_YOU),
        rgb(WAITING_STRIPE_HOT),
    );
    let (a, b, seg) = if t < 0.65 {
        (cold, mid, t / 0.65)
    } else {
        (mid, hot, (t - 0.65) / 0.35)
    };
    Color::Rgb(
        lerp(a.0, b.0, seg),
        lerp(a.1, b.1, seg),
        lerp(a.2, b.2, seg),
    )
}

/// The static (non-animated) running mark used everywhere except a
/// session's own title-row state block — see [`running_glyph`]'s doc
/// comment for why the two are split.
pub fn running_static_glyph() -> &'static str {
    match icon_mode() {
        IconMode::Plain => "\u{25b6}", // ▶
        IconMode::Nerd => "\u{f04b}",  // nf-fa-play
    }
}

/// `State::Permission`'s glyph — Ajeesh's pick from the 2026-09-07 visual
/// spike (`tmp/permission-spike/show.sh`, candidate 3): the Nerd Font lock
/// (U+F023) in Nerd mode, falling back to a bare `!` in Plain mode (the
/// spike's agreed fallback — no plain-Unicode lock reads clearly at one
/// cell). Unlike Waiting's `●`, the lock is *not* mode-invariant, so it
/// follows the same `for(mode)` split as [`harness_glyph_for`].
pub fn permission_glyph() -> &'static str {
    permission_glyph_for(icon_mode())
}

fn permission_glyph_for(mode: IconMode) -> &'static str {
    match mode {
        IconMode::Nerd => "\u{f023}", // nf-fa-lock
        IconMode::Plain => "!",
    }
}

/// The six actions a tile's current/recent-action text can name, coarse
/// enough to survive both harnesses' actual vocabularies (`claude/
/// action_line.rs`'s `editing`/`reading`/`searching`/`delegating`/
/// `running` prefixes, `opencode/action_line.rs`'s `editing`/`running`
/// prefixes plus its prefix-less raw shell-command text, and the mosaic
/// fixtures' own `read`/`grep`/`shell`/`write` vocabulary) — see
/// `block`'s prefix classifier for the mapping.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Verb {
    Edit,
    Read,
    Search,
    Shell,
    Fetch,
    Other,
}

pub fn verb_glyph(verb: Verb) -> &'static str {
    match (icon_mode(), verb) {
        (IconMode::Nerd, Verb::Edit) => "\u{f044}",
        (IconMode::Nerd, Verb::Read) => "\u{f02d}",
        (IconMode::Nerd, Verb::Search) => "\u{f002}",
        (IconMode::Nerd, Verb::Shell) => "\u{f120}",
        (IconMode::Nerd, Verb::Fetch) => "\u{f0ac}",
        (IconMode::Nerd, Verb::Other) => "\u{f013}",
        (IconMode::Plain, Verb::Edit) => "✎",
        (IconMode::Plain, Verb::Read) => "▸",
        (IconMode::Plain, Verb::Search) => "⌕",
        (IconMode::Plain, Verb::Shell) => "$",
        (IconMode::Plain, Verb::Fetch) => "⇣",
        (IconMode::Plain, Verb::Other) => "·",
    }
}

/// The title row's leading harness icon (`client.md`'s `SessionId
/// ::harness`, e.g. `"claude"`/`"opencode"`). Claude is U+274A "eight
/// teardrop-spoked propeller asterisk" in *both* modes — it's plain
/// Unicode, no Nerd font needed, so Plain mode shows it same as Nerd.
/// OpenCode has no plain-Unicode equivalent that reads clearly at one
/// cell, so it stays `None` in Plain mode — `block::render` falls back to
/// [`harness_label`]'s text tag alone there (2026-09-06) — same as any
/// harness string this table doesn't recognize at all (the mosaic
/// fixtures' `HarnessKind("fixture")` among them, which gets no glyph and
/// no label).
pub fn harness_glyph(harness: &str) -> Option<&'static str> {
    harness_glyph_for(icon_mode(), harness)
}

/// [`harness_glyph`]'s underlying match, factored out so a unit test can
/// exercise Plain mode deterministically without depending on
/// [`set_icon_mode`] (a process-wide `OnceLock` that panics on a second
/// call, so a test can't flip it without racing every other icon-mode-
/// dependent test in this binary).
fn harness_glyph_for(mode: IconMode, harness: &str) -> Option<&'static str> {
    match (mode, harness) {
        (_, "claude") => Some("\u{274a}"),
        (IconMode::Nerd, "opencode") => Some("\u{e795}"),
        _ => None,
    }
}

/// The title row's text tag next to the harness glyph (2026-09-06: the
/// glyph alone doesn't tell Claude from OpenCode apart, so a lowercase
/// name rides beside it). Same two harnesses [`harness_glyph`] recognizes,
/// same `None` for anything else (including the mosaic fixtures'
/// `"fixture"` harness) — unlike the glyph, this never depends on icon
/// mode, since a text label reads the same in Plain and Nerd.
pub fn harness_label(harness: &str) -> Option<&'static str> {
    match harness {
        "claude" => Some("claude"),
        "opencode" => Some("opencode"),
        _ => None,
    }
}

/// A sparkline cell's colour when its bucket's changes were mostly the
/// session's own work vs. mostly its subagents' (2026-09-06 follow-up to
/// the sparkline design, `spark_glyph`'s doc comment). Tokyo Night
/// purple — no attention state (`STATUS_RUNNING`/`STATUS_NEEDS_YOU`) or
/// other UI meaning uses this color, so a purple cell reads as "not the
/// main agent" without colliding with anything else on screen.
pub const SPARK_SUBAGENT: Color = Color::Rgb(0xbb, 0x9a, 0xf7);

/// The handle row sparkline's per-bucket glyph and color
/// (`tasks/2026-09-06-dashboard-activity-sparkline.design.md` §4,
/// requirements R7/R8/R12): a cell's height still comes from its total
/// change count — 0 draws the dim baseline `▁` so the zero-activity row
/// stays visible; 1 or more picks the matching step of the seven-glyph
/// ramp, capped at 7 (a total of 7 or more draws the full `█`). A
/// non-zero cell's colour (2026-09-06 follow-up) marks who did most of
/// that bucket's work: [`SPARK_SUBAGENT`] when subagent changes
/// outnumber the session's own, `TEXT_SECONDARY` otherwise — a tie goes
/// to the session's own work, on the reasoning that the main agent is
/// always the thing this tile represents. Identical in both icon modes
/// (R13).
pub fn spark_glyph(cell: super::ActivityCell) -> (&'static str, Color) {
    const RAMP: [&str; 7] = [
        "\u{2582}", "\u{2583}", "\u{2584}", "\u{2585}", "\u{2586}", "\u{2587}", "\u{2588}",
    ];
    let total = cell.total();
    if total == 0 {
        return ("\u{2581}", TEXT_DIM);
    }
    let idx = (total as usize).min(RAMP.len()) - 1;
    let color = if cell.subs > cell.own {
        SPARK_SUBAGENT
    } else {
        TEXT_SECONDARY
    };
    (RAMP[idx], color)
}

#[cfg(test)]
#[path = "palette_tests.rs"]
mod tests;
