use super::*;

fn sample_view(state: State, action: Option<&str>) -> SessionView {
    SessionView {
        session_id: crate::snapshot::SessionId::new(crate::snapshot::HarnessKind("claude"), "s1"),
        nick: "Heimdall".into(),
        title: "Fix push notification token refresh".into(),
        state,
        age: "6m".into(),
        age_secs: 360,
        wait_m: None,
        action: action.map(String::from),
        subs: vec![],
        recent: vec![],
        files: vec![],
        assistant_text: String::new(),
        user_prompt: String::new(),
        activity: [crate::mosaic::ActivityCell::default(); crate::mosaic::ACTIVITY_BUCKETS],
    }
}

#[test]
fn title_falls_back_to_wire_title_when_present() {
    let mut v = sample_view(State::Running, None);
    v.title = "Fix push notification token refresh".into();
    v.user_prompt = "reproduce the login bug".into();
    assert_eq!(
        resolve_title_text(&v),
        "Fix push notification token refresh"
    );
}

#[test]
fn title_falls_back_to_first_line_of_user_prompt_when_wire_title_is_empty() {
    let mut v = sample_view(State::Running, None);
    v.title = String::new();
    v.user_prompt = "**Reset** local D1 DB\nand rerun migrations".into();
    assert_eq!(resolve_title_text(&v), "Reset local D1 DB");
}

#[test]
fn title_falls_back_to_nickname_when_wire_title_and_user_prompt_are_both_empty() {
    let mut v = sample_view(State::Running, None);
    v.title = String::new();
    v.user_prompt = String::new();
    assert_eq!(resolve_title_text(&v), "Heimdall");
}

#[test]
fn strip_markdown_removes_bold_backticks_heading_and_collapses_blanks() {
    let input = "# Title\n\nSome **bold** and `code` here.\n\n\nNext.";
    let out = strip_markdown(input);
    assert!(!out.contains('#'), "heading marker leaked: {out:?}");
    assert!(!out.contains("**"), "bold markers leaked: {out:?}");
    assert!(!out.contains('`'), "backtick leaked: {out:?}");
    assert!(
        !out.contains("\n\n\n"),
        "blank-line run not collapsed: {out:?}"
    );
    assert!(out.contains("Some bold and code here."));
}

#[test]
fn parse_action_classifies_both_harnesses_and_the_fixture_vocabulary() {
    assert_eq!(parse_action("editing: foo.rs").0, Verb::Edit);
    assert_eq!(parse_action("reading: main.rs").0, Verb::Read);
    assert_eq!(parse_action("searching: pattern").0, Verb::Search);
    assert_eq!(parse_action("delegating: reviewer").0, Verb::Other);
    assert_eq!(parse_action("running: cargo build").0, Verb::Shell);
    // Fixture-only vocabulary (`mosaic::fixtures::design_center`),
    // distinct from what the real adapters emit.
    assert_eq!(parse_action("read: LegacyTitle.tsx").0, Verb::Read);
    assert_eq!(parse_action("grep: R5.2").0, Verb::Search);
    assert_eq!(parse_action("shell: cargo build").0, Verb::Shell);
    assert_eq!(parse_action("write: src/args.rs").0, Verb::Edit);
    // Opencode's shell tool: no "verb: " prefix at all.
    let (verb, obj) = parse_action("npm test");
    assert_eq!(verb, Verb::Shell);
    assert_eq!(obj, "npm test");
}

#[test]
fn parse_action_reduces_a_bare_path_remainder_to_its_basename() {
    let (_, obj) = parse_action("editing: /Users/dev/project/src/main.rs");
    assert_eq!(obj, "main.rs");
    // A command remainder with spaces is never basename-reduced, even
    // if it contains slashes.
    let (_, obj) = parse_action("running: mkdir -p /Users/dev/tmp");
    assert_eq!(obj, "mkdir -p /Users/dev/tmp");
}

#[test]
fn state_block_right_alignment_holds_at_three_widths() {
    // Wide (>=30): full "glyph word age"; narrow (<30, >=12): "glyph
    // age" only; minimal (<12): the whole block collapses to two lines
    // and there's no title row with a right-aligned block at all.
    for wi in [60u16, 20, 8] {
        let s = sample_view(State::Running, Some("editing: main.rs"));
        let mut term = ratatui::Terminal::new(ratatui::backend::TestBackend::new(wi, 6)).unwrap();
        term.draw(|f| {
            render(f, &s, 0, 0, wi, 6, 6, 0, false, 0);
        })
        .unwrap();
        let buf = term.backend().buffer();
        let row0: String = (0..wi).map(|x| buf[(x, 0)].symbol()).collect();
        if wi >= 30 {
            assert!(row0.contains("running 6m"), "wide row: {row0:?}");
        } else if wi >= 12 {
            assert!(
                row0.contains("6m") && !row0.contains("running"),
                "narrow row must drop the state word: {row0:?}"
            );
        } else {
            assert!(row0.contains("6m"), "minimal row: {row0:?}");
        }
    }
}

// --- Harness text tag next to the title-row glyph (2026-09-06: the
// glyph alone can't tell Claude from OpenCode apart).

#[test]
fn harness_tag_joins_the_glyph_at_forty_columns_and_up() {
    let s = sample_view(State::Running, None);
    let (wi, h) = (40u16, 6u16);
    let mut term = ratatui::Terminal::new(ratatui::backend::TestBackend::new(wi, h)).unwrap();
    term.draw(|f| {
        render(f, &s, 0, 0, wi, h, h, 0, false, 0);
    })
    .unwrap();
    let buf = term.backend().buffer();
    let row0: String = (0..wi).map(|x| buf[(x, 0)].symbol()).collect();
    let tag_idx = row0
        .find("\u{274a} claude ")
        .unwrap_or_else(|| panic!("row0 must carry the glyph+label tag: {row0:?}"));
    let title_idx = row0
        .find("Fix")
        .unwrap_or_else(|| panic!("row0 must still carry the title: {row0:?}"));
    assert!(tag_idx < title_idx, "tag must precede the title: {row0:?}");
}

#[test]
fn harness_tag_drops_the_label_but_keeps_the_glyph_between_thirty_and_forty() {
    let s = sample_view(State::Running, None);
    let (wi, h) = (35u16, 6u16);
    let mut term = ratatui::Terminal::new(ratatui::backend::TestBackend::new(wi, h)).unwrap();
    term.draw(|f| {
        render(f, &s, 0, 0, wi, h, h, 0, false, 0);
    })
    .unwrap();
    let buf = term.backend().buffer();
    let row0: String = (0..wi).map(|x| buf[(x, 0)].symbol()).collect();
    assert!(row0.contains('\u{274a}'), "glyph must still show: {row0:?}");
    assert!(
        !row0.contains("claude"),
        "label must not show yet: {row0:?}"
    );
}

#[test]
fn harness_tag_and_glyph_both_drop_below_thirty_columns() {
    let s = sample_view(State::Running, None);
    let (wi, h) = (25u16, 6u16);
    let mut term = ratatui::Terminal::new(ratatui::backend::TestBackend::new(wi, h)).unwrap();
    term.draw(|f| {
        render(f, &s, 0, 0, wi, h, h, 0, false, 0);
    })
    .unwrap();
    let buf = term.backend().buffer();
    let row0: String = (0..wi).map(|x| buf[(x, 0)].symbol()).collect();
    assert!(!row0.contains('\u{274a}'), "glyph must not show: {row0:?}");
    assert!(!row0.contains("claude"), "label must not show: {row0:?}");
}

#[test]
fn harness_label_maps_known_harnesses_and_leaves_others_untagged() {
    assert_eq!(palette::harness_label("opencode"), Some("opencode"));
    assert_eq!(palette::harness_label("fixture"), None);
}

#[test]
fn width_below_twelve_shows_glyph_age_then_nickname_on_two_lines() {
    let s = sample_view(State::NeedsYou, None);
    let mut term = ratatui::Terminal::new(ratatui::backend::TestBackend::new(8, 4)).unwrap();
    term.draw(|f| {
        render(f, &s, 0, 0, 8, 4, 4, 0, false, 0);
    })
    .unwrap();
    let buf = term.backend().buffer();
    let row0: String = (0..8).map(|x| buf[(x, 0)].symbol()).collect();
    let row1: String = (0..8).map(|x| buf[(x, 1)].symbol()).collect();
    assert!(row0.contains('6') && row0.contains('m'), "row0: {row0:?}");
    assert!(
        row1.contains("Heim"),
        "row1 must carry the nickname: {row1:?}"
    );
}

#[test]
fn height_three_or_less_shows_only_title_and_handle_rows() {
    let s = sample_view(State::Question, None);
    let mut term = ratatui::Terminal::new(ratatui::backend::TestBackend::new(50, 3)).unwrap();
    let report = term
        .draw(|f| {
            render(f, &s, 0, 0, 50, 3, 3, 0, false, 0);
        })
        .unwrap()
        .buffer
        .clone();
    let row2: String = (0..50).map(|x| report[(x, 2)].symbol()).collect();
    assert!(
        row2.trim().is_empty(),
        "a height-3 tile must draw only title+handle, row 2 was: {row2:?}"
    );
}

// --- Activity sparkline (`tasks/2026-09-06-dashboard-activity-sparkline
// .design.md` §4, §5) and its subagent-spacer sibling.

#[test]
fn handle_row_sparkline_ends_at_the_last_inner_column_when_it_fits() {
    let mut s = sample_view(State::Running, None);
    s.nick = "Velu".into();
    let line = handle_line(&s, 40);
    let text: String = line.spans.iter().map(|sp| sp.content.as_ref()).collect();
    assert_eq!(
        text.chars().count(),
        40,
        "the row must fill exactly the inner width: {text:?}"
    );
    assert!(
        text.starts_with("Velu"),
        "nickname must still lead the row: {text:?}"
    );
    let tail: String = {
        let rev: String = text.chars().rev().take(12).collect();
        rev.chars().rev().collect()
    };
    assert_eq!(
        tail,
        "\u{2581}".repeat(12),
        "12 baseline cells (no recorded history) must end at the last inner column: {text:?}"
    );
}

#[test]
fn handle_row_omits_the_sparkline_when_it_does_not_fit() {
    let mut s = sample_view(State::Running, None);
    s.nick = "Velu".into();
    // "Velu".len() + 2 + 12 == 18, one column short of fitting in 17.
    let line = handle_line(&s, 17);
    let text: String = line.spans.iter().map(|sp| sp.content.as_ref()).collect();
    assert_eq!(
        text, "Velu",
        "nickname must render exactly as it always did when the graph can't fit"
    );
}

#[test]
fn a_spacer_row_separates_action_rows_from_subagent_rows() {
    let mut s = sample_view(State::Running, Some("editing: a.rs"));
    s.recent = vec!["reading: b.rs".into()];
    s.subs = vec![SubagentView {
        nick: "Frigg".into(),
        action: "editing: layout.rs".into(),
        state: State::Running,
    }];
    let (w, h) = (40u16, 8u16);
    let mut term = ratatui::Terminal::new(ratatui::backend::TestBackend::new(w, h)).unwrap();
    term.draw(|f| {
        render(f, &s, 0, 0, w, h, h, 0, false, 0);
    })
    .unwrap();
    let buf = term.backend().buffer();
    let bare_bar_rows: usize = (0..h)
        .filter(|&y| {
            let row: String = (0..w).map(|x| buf[(x, y)].symbol()).collect();
            row.trim() == "\u{2502}"
        })
        .count();
    assert_eq!(
        bare_bar_rows, 1,
        "exactly one bare `\u{2502}` spacer row must separate the action rows from the subagent rows"
    );
}

fn row_with(buf: &ratatui::buffer::Buffer, w: u16, h: u16, needle: &str) -> String {
    (0..h)
        .map(|y| {
            (0..w)
                .map(|x| buf[(x, y)].symbol().to_string())
                .collect::<String>()
        })
        .find(|row: &String| row.contains(needle))
        .unwrap_or_else(|| panic!("no row contained {needle:?}"))
}

#[test]
fn running_subagent_row_carries_the_animated_spinner_on_the_title_row_s_tick() {
    // 2026-09-06 reversal: a subagent is an actor, not a tally entry — its
    // glyph must move with the same `tick` the parent tile's own
    // title-row state block uses, not sit on the static mark.
    let mut s = sample_view(State::Running, Some("editing: a.rs"));
    s.subs = vec![SubagentView {
        nick: "Frigg".into(),
        action: "editing: layout.rs".into(),
        state: State::Running,
    }];
    let (w, h) = (40u16, 8u16);
    let mut rows = [String::new(), String::new()];
    for (i, tick) in [0usize, 1usize].into_iter().enumerate() {
        let mut term = ratatui::Terminal::new(ratatui::backend::TestBackend::new(w, h)).unwrap();
        term.draw(|f| {
            render(f, &s, 0, 0, w, h, h, tick, false, 0);
        })
        .unwrap();
        let row = row_with(term.backend().buffer(), w, h, "Frigg");
        assert!(
            row.contains(palette::running_glyph(tick)),
            "tick {tick}: subagent row must carry that tick's spinner frame, got {row:?}"
        );
        rows[i] = row;
    }
    assert_ne!(
        rows[0], rows[1],
        "the subagent row's glyph must differ between tick 0 and tick 1: {rows:?}"
    );
}

// --- State stripe (design doc "Tile" section: "One-column stripe at the
// left edge in state color", built 2026-09-06 on top of "Chosen
// direction"). Every test below calls `render` with `origin_x = 1` so the
// stripe (drawn at `origin_x - 1`) lands in column 0 of the test's own
// buffer — mirroring the real call from `frame::draw_tile`, where
// `origin_x` is always `plate.x + 1`, one past the plate's own left inset
// column.

fn fg_at_needle(
    buf: &ratatui::buffer::Buffer,
    w: u16,
    h: u16,
    needle: &str,
) -> ratatui::style::Color {
    for y in 0..h {
        let row: String = (0..w).map(|x| buf[(x, y)].symbol()).collect();
        if let Some(idx) = row.find(needle) {
            return buf[(idx as u16, y)].fg;
        }
    }
    panic!("no row contained {needle:?}");
}

fn rgb_of(c: ratatui::style::Color) -> (u8, u8, u8) {
    match c {
        ratatui::style::Color::Rgb(r, g, b) => (r, g, b),
        other => panic!("expected an Rgb stripe color, got {other:?}"),
    }
}

#[test]
fn waiting_tile_stripe_scans_full_height_with_a_bright_head() {
    // The waiting stripe is a Knight-Rider bounce, not a flat fill: every
    // row still carries the glyph (full height), but the scan head brightens
    // one end while the tail fades, so the column is not one uniform color.
    // At `scan_ms = 0` the head sits on the top row, so row 0 is the
    // brightest.
    let s = sample_view(State::NeedsYou, None);
    let (wi, h) = (30u16, 6u16);
    let mut term = ratatui::Terminal::new(ratatui::backend::TestBackend::new(wi + 1, h)).unwrap();
    term.draw(|f| {
        render(f, &s, 1, 0, wi, h, h, 0, false, 0);
    })
    .unwrap();
    let buf = term.backend().buffer();
    for y in 0..h {
        assert_eq!(
            buf[(0, y)].symbol(),
            "\u{258c}",
            "row {y} must carry the stripe glyph full height"
        );
    }
    let colors: Vec<(u8, u8, u8)> = (0..h).map(|y| rgb_of(buf[(0, y)].fg)).collect();
    assert!(
        colors.iter().any(|&c| c != colors[0]),
        "an animated stripe must not be one uniform color: {colors:?}"
    );
    let brightness = |c: (u8, u8, u8)| c.0 as u32 + c.1 as u32 + c.2 as u32;
    assert!(
        brightness(colors[0]) > brightness(colors[(h - 1) as usize]),
        "at scan_ms=0 the head is on the top row, so it must be brighter \
         than the bottom row: {colors:?}"
    );
}

#[test]
fn scan_intensity_bounces_and_never_falls_below_the_floor() {
    let h = 12u16;
    // At t=0 the head is on the top row (full intensity there).
    assert!((scan_intensity(0, h, 0) - 1.0).abs() < 1e-9);
    // Half a period later the head has reached the bottom row.
    let bottom = scan_intensity(h - 1, h, SCAN_PERIOD_MS / 2);
    assert!(
        bottom > 0.9,
        "head should sit on the bottom row at half a period: {bottom}"
    );
    // Every row, at every phase sampled, stays at or above the floor so the
    // stripe never disappears.
    for ms in (0..SCAN_PERIOD_MS).step_by(37) {
        for row in 0..h {
            assert!(
                scan_intensity(row, h, ms) >= SCAN_FLOOR - 1e-9,
                "row {row} at {ms}ms dropped below the floor"
            );
        }
    }
}

#[test]
fn running_tile_stripe_is_running_color_in_every_row() {
    let s = sample_view(State::Running, Some("editing: main.rs"));
    let (wi, h) = (30u16, 6u16);
    let mut term = ratatui::Terminal::new(ratatui::backend::TestBackend::new(wi + 1, h)).unwrap();
    term.draw(|f| {
        render(f, &s, 1, 0, wi, h, h, 0, false, 0);
    })
    .unwrap();
    let buf = term.backend().buffer();
    for y in 0..h {
        assert_eq!(buf[(0, y)].symbol(), "\u{258c}");
        assert_eq!(buf[(0, y)].fg, palette::STATUS_RUNNING);
    }
}

#[test]
fn stripe_is_omitted_below_three_inner_columns() {
    // layout.md R5.3's "colour only" regime at `wi < 3` already paints the
    // whole cell — there's no content column left of which to place a
    // distinct stripe, so it must not draw one at all.
    let s = sample_view(State::NeedsYou, None);
    let (wi, h) = (2u16, 4u16);
    let mut term = ratatui::Terminal::new(ratatui::backend::TestBackend::new(wi + 1, h)).unwrap();
    term.draw(|f| {
        render(f, &s, 1, 0, wi, h, h, 0, false, 0);
    })
    .unwrap();
    let buf = term.backend().buffer();
    for y in 0..h {
        assert_ne!(
            buf[(0, y)].symbol(),
            "\u{258c}",
            "row {y} must not carry a stripe below wi=3"
        );
    }
}

#[test]
fn selected_tile_highlights_the_title_bar_and_leaves_the_stripe_on_state() {
    let mut s = sample_view(State::Running, Some("editing: main.rs"));
    s.recent = vec!["reading: b.rs".into()];
    let (wi, h) = (30u16, 6u16);
    let mut term = ratatui::Terminal::new(ratatui::backend::TestBackend::new(wi + 1, h)).unwrap();
    term.draw(|f| {
        render(f, &s, 1, 0, wi, h, h, 0, true, 0);
    })
    .unwrap();
    let buf = term.backend().buffer();
    // 2026-09-08: selection moved off the stripe onto the title bar. The
    // stripe now stays on its state color even when selected (a running
    // tile's stripe is STATUS_RUNNING, never ACCENT), so its state reads
    // regardless of focus.
    assert_eq!(buf[(0, 0)].symbol(), "\u{258c}");
    assert_eq!(
        buf[(0, 0)].fg,
        palette::STATUS_RUNNING,
        "a selected tile's stripe must keep its state color, not turn accent"
    );
    // The whole title row (row 0, columns origin_x..origin_x+wi) carries the
    // selection background — that is the focus indicator now.
    for x in 1..=wi {
        assert_eq!(
            buf[(x, 0)].bg,
            palette::SELECTION_BG,
            "title-bar column {x} must carry the selection background"
        );
    }
    // A non-title row must not be highlighted — the fill is the title bar
    // only, not the whole tile.
    assert_ne!(
        buf[(1, h - 1)].bg,
        palette::SELECTION_BG,
        "only the title row is highlighted, not the tile body"
    );
    // Tree connectors stay TEXT_DIM even when selected (selection never
    // recolored them; that is unchanged by the title-bar move).
    let mut saw_connector = false;
    for y in 0..h {
        let glyph = buf[(1, y)].symbol();
        if glyph == "\u{251c}" || glyph == "\u{2514}" {
            saw_connector = true;
            assert_eq!(
                buf[(1, y)].fg,
                palette::TEXT_DIM,
                "row {y} connector must stay dim on a selected tile"
            );
        }
    }
    assert!(
        saw_connector,
        "test setup (action + recent) must produce at least one tree connector row"
    );
}

// --- "Body recedes, ask comes forward" (2026-09-06): the elastic
// final-assistant-text block's last paragraph renders `TEXT_PRIMARY`,
// every earlier paragraph stays `TEXT_DIM`.

#[test]
fn two_paragraph_waiting_body_dims_the_earlier_paragraph_and_keeps_the_last_one_primary() {
    let mut s = sample_view(State::NeedsYou, None);
    s.assistant_text = "First paragraph text here.\n\nSecond paragraph is the actual ask.".into();
    let (wi, h) = (40u16, 10u16);
    let mut term = ratatui::Terminal::new(ratatui::backend::TestBackend::new(wi, h)).unwrap();
    term.draw(|f| {
        render(f, &s, 0, 0, wi, h, h, 0, false, 0);
    })
    .unwrap();
    let buf = term.backend().buffer();
    assert_eq!(
        fg_at_needle(buf, wi, h, "First paragraph"),
        palette::TEXT_DIM,
        "the earlier paragraph must stay dim"
    );
    assert_eq!(
        fg_at_needle(buf, wi, h, "Second paragraph"),
        palette::TEXT_PRIMARY,
        "the last paragraph must come forward as primary"
    );
}

#[test]
fn single_paragraph_waiting_body_is_all_primary() {
    let mut s = sample_view(State::NeedsYou, None);
    s.assistant_text = "Only one paragraph, no blank line anywhere in it.".into();
    let (wi, h) = (40u16, 10u16);
    let mut term = ratatui::Terminal::new(ratatui::backend::TestBackend::new(wi, h)).unwrap();
    term.draw(|f| {
        render(f, &s, 0, 0, wi, h, h, 0, false, 0);
    })
    .unwrap();
    let buf = term.backend().buffer();
    assert_eq!(
        fg_at_needle(buf, wi, h, "Only one paragraph"),
        palette::TEXT_PRIMARY,
        "a single paragraph (no blank line) must render entirely primary"
    );
}

#[test]
fn waiting_subagent_row_stays_the_static_dot_across_ticks() {
    let mut s = sample_view(State::Running, Some("editing: a.rs"));
    s.subs = vec![SubagentView {
        nick: "Frigg".into(),
        action: "editing: layout.rs".into(),
        state: State::NeedsYou,
    }];
    let (w, h) = (40u16, 8u16);
    for tick in [0usize, 1usize] {
        let mut term = ratatui::Terminal::new(ratatui::backend::TestBackend::new(w, h)).unwrap();
        term.draw(|f| {
            render(f, &s, 0, 0, w, h, h, tick, false, 0);
        })
        .unwrap();
        let row = row_with(term.backend().buffer(), w, h, "Frigg");
        assert!(
            row.contains('\u{25cf}'),
            "tick {tick}: waiting subagent row must stay \u{25cf}, got {row:?}"
        );
    }
}

// --- Item 8: State::Permission reaches its own Bucket, distinct from Waiting ---

#[test]
fn permission_state_resolves_to_its_own_bucket_word_and_color() {
    assert_eq!(resolve_bucket(State::Permission), Bucket::Permission);
    assert_ne!(
        resolve_bucket(State::Permission),
        resolve_bucket(State::Question),
        "Permission must not collapse into the Waiting bucket that Question/NeedsYou share"
    );
    assert_eq!(bucket_word(Bucket::Permission), "permission");
    assert_ne!(
        bucket_color(Bucket::Permission),
        bucket_color(Bucket::Waiting),
        "Permission's tile color must be distinct from plain waiting"
    );
}

#[test]
fn permission_tile_renders_the_permission_word_and_a_distinct_stripe_color() {
    let s = sample_view(State::Permission, None);
    let (wi, h) = (30u16, 6u16);
    let mut term = ratatui::Terminal::new(ratatui::backend::TestBackend::new(wi + 1, h)).unwrap();
    term.draw(|f| {
        render(f, &s, 1, 0, wi, h, h, 0, false, 0);
    })
    .unwrap();
    let buf = term.backend().buffer();
    let row = row_with(buf, wi + 1, h, "permission");
    assert!(
        row.contains("permission"),
        "title row's state block must render the word \"permission\", not \"waiting\": {row:?}"
    );
    for y in 0..h {
        assert_eq!(buf[(0, y)].symbol(), "\u{258c}");
        assert_eq!(
            buf[(0, y)].fg,
            palette::STATUS_PERMISSION,
            "row {y} stripe must be the permission color, distinct from needs-you amber"
        );
    }
}

#[test]
fn unknown_state_renders_a_distinct_card_word_and_bucket() {
    assert_eq!(resolve_bucket(State::Unknown), Bucket::Unknown);
    assert_eq!(bucket_word(Bucket::Unknown), "unknown");
    let s = sample_view(State::Unknown, None);
    let (wi, h) = (30u16, 6u16);
    let mut term = ratatui::Terminal::new(ratatui::backend::TestBackend::new(wi + 1, h)).unwrap();
    term.draw(|f| {
        render(f, &s, 1, 0, wi, h, h, 0, false, 0);
    })
    .unwrap();
    let row = row_with(term.backend().buffer(), wi + 1, h, "unknown");
    assert!(row.contains("unknown"));
}
