use super::*;

use ratatui::backend::TestBackend;
use ratatui::Terminal;

/// Design doc "Chosen direction" -> "Color by status, with restraint",
/// 2026-09-06 follow-up: the identity dot is dropped from the frame's
/// title border — the project name itself carries the identity hue, bold,
/// and nothing else in that row does (every signal shown once).
#[test]
fn border_top_drops_the_identity_dot_and_colors_the_name_itself() {
    let identity = palette::identity_color(1); // green, per IDENTITY_HUES
    let mut term = Terminal::new(TestBackend::new(60, 3)).unwrap();
    term.draw(|f| {
        draw_border_top(f, Rect::new(0, 0, 60, 3), "opencode-mcp", identity, 0, 0, 0);
    })
    .unwrap();
    let buf = term.backend().buffer();
    let row: String = (0..60).map(|x| buf[(x, 0)].symbol()).collect();
    assert!(
        !row.contains('\u{25cf}'),
        "the identity dot (\u{25cf}) must be gone from the title row: {row:?}"
    );
    let idx = row
        .find("opencode-mcp")
        .expect("name must render in the title row");
    let cell = &buf[(idx as u16, 0)];
    assert_eq!(
        cell.fg, identity,
        "the name's own first cell must carry the identity hue"
    );
    assert!(
        cell.modifier.contains(Modifier::BOLD),
        "the name must stay bold"
    );
}

/// The need/run count dots (`\u{25cf} N`) are a different, unrelated use of
/// the same glyph — dropping the identity dot must not touch them.
#[test]
fn border_top_keeps_the_needs_you_count_dot_when_present() {
    let identity = palette::identity_color(0);
    let mut term = Terminal::new(TestBackend::new(60, 3)).unwrap();
    term.draw(|f| {
        draw_border_top(f, Rect::new(0, 0, 60, 3), "solo", identity, 2, 0, 0);
    })
    .unwrap();
    let buf = term.backend().buffer();
    let row: String = (0..60).map(|x| buf[(x, 0)].symbol()).collect();
    assert!(
        row.contains("\u{25cf} 2"),
        "the needs-you count badge must still render: {row:?}"
    );
}
