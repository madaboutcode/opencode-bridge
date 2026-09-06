use super::*;
use crate::mosaic::fixtures;
use ratatui::backend::TestBackend;
use ratatui::Terminal;
use std::collections::HashMap;

fn render_at(w: u16, h: u16) -> (DrawReport, Terminal<TestBackend>) {
    let (sessions, naming, now) = fixtures::design_center();
    let mut term = Terminal::new(TestBackend::new(w, h)).expect("test backend");
    let mut report = None;
    let mut caches = RenderCaches::new();
    let activity = HashMap::new();
    term.draw(|f| {
        let area = f.area();
        report = Some(draw(
            f,
            area,
            &sessions,
            &naming,
            now,
            10,
            "10m",
            None,
            &mut caches,
            &activity,
            &[],
            QuotaWindowMode::Session,
        ));
    })
    .expect("draw");
    (report.expect("report set"), term)
}

#[test]
fn design_center_draws_regions_and_tiles_without_panicking() {
    let (report, term) = render_at(150, 42);
    assert!(!report.too_small);
    assert!(report.empty_state.is_none());
    assert!(!report.regions.is_empty(), "must draw at least one region");
    let total_tiles: usize = report.regions.iter().map(|r| r.tiles.len()).sum();
    assert!(total_tiles > 0, "must draw at least one session tile");

    let buf = term.backend().buffer();
    let full: String = (0..42)
        .map(|y| (0..150).map(|x| buf[(x, y)].symbol()).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        full.contains('\u{256d}'),
        "must draw at least one region's rounded top-left corner: {full}"
    );
    assert!(
        full.contains("sessions"),
        "header brand text must appear: {full}"
    );
    assert!(full.contains("move"), "footer key bar must appear: {full}");
}

#[test]
fn selected_tile_renders_with_the_accent_arrow() {
    let (sessions, naming, now) = fixtures::design_center();
    let mut term = Terminal::new(TestBackend::new(150, 42)).expect("test backend");
    let mut caches = RenderCaches::new();
    let activity = HashMap::new();
    let real_nick = naming
        .nickname_of(&crate::snapshot::SessionId::new(
            crate::snapshot::HarnessKind("fixture"),
            "wd-1",
        ))
        .expect("wd-1 must have a claimed nickname")
        .display_word();
    let sel = SelectedTile {
        project_idx: 0,
        nick: real_nick,
    };
    term.draw(|f| {
        let area = f.area();
        draw(
            f,
            area,
            &sessions,
            &naming,
            now,
            10,
            "10m",
            Some(&sel),
            &mut caches,
            &activity,
            &[],
            QuotaWindowMode::Session,
        );
    })
    .expect("draw");
    let buf = term.backend().buffer();
    let full: String = (0..42)
        .map(|y| (0..150).map(|x| buf[(x, y)].symbol()).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        full.contains('\u{25b8}'),
        "selected tile's title row must carry the accent arrow: {full}"
    );
}
