use super::*;
use crate::quota::model::{Account, QuotaWindow, QuotaWindowStatus, RowState, WindowKind};
use crate::shell::nav::Direction;
use crate::snapshot::{
    AttentionState, HarnessKind, ObservationStatus, ProjectId, SessionId, SessionSnapshot,
};
use chrono::TimeZone;
use ratatui::backend::TestBackend;
use ratatui::Terminal as RTerminal;
use std::path::PathBuf;

fn snap(session: &str, project: &str) -> SessionSnapshot {
    SessionSnapshot {
        session_id: SessionId::new(HarnessKind("test"), session),
        observation: ObservationStatus::Current,
        project_id: ProjectId::from_canonical(PathBuf::from(project)),
        parent_id: None,
        attention: AttentionState::running_at(Timestamp::from_epoch_millis(0)),
        current_action: None,
        wire_title: None,
        model: None,
        usage: None,
        final_assistant_text: None,
        last_user_prompt: None,
        files_touched: vec![],
        recent_actions: vec![],
        created_at: Timestamp::from_epoch_millis(0),
        last_updated: Timestamp::from_epoch_millis(0),
    }
}

#[test]
fn quit_key_sets_should_quit_from_main_screen() {
    let mut app = App::new();
    app.handle_action(Action::Quit);
    assert!(app.should_quit());
}

#[test]
fn render_without_health_receiver_omits_health_group() {
    let mut app = App::new();
    app.apply_events(
        vec![SessionEvent::Snapshot(Box::new(snap("s1", "/tmp/proj")))],
        Timestamp::from_epoch_millis(0),
    );
    let mut term = RTerminal::new(TestBackend::new(150, 24)).unwrap();
    term.draw(|f| app.render(f, Timestamp::from_epoch_millis(0)))
        .unwrap();
    let header: String = (0..150)
        .map(|x| term.backend().buffer()[(x, 0)].symbol())
        .collect();
    assert!(!header.contains("opencode"), "header was: {header:?}");
    assert!(!header.contains("claude"), "header was: {header:?}");
}

#[test]
fn quit_key_closes_help_instead_of_quitting_when_overlay_open() {
    let mut app = App::new();
    app.handle_action(Action::ToggleHelp);
    assert!(app.help_open);
    app.handle_action(Action::Quit);
    assert!(!app.help_open, "Esc/q must close the overlay first");
    assert!(
        !app.should_quit(),
        "must not also quit the process in the same keypress"
    );
}

#[test]
fn navigation_selects_a_real_tile_after_one_render() {
    let mut app = App::new();
    app.apply_events(
        vec![
            SessionEvent::Snapshot(Box::new(snap("s1", "/tmp/proj"))),
            SessionEvent::Snapshot(Box::new(snap("s2", "/tmp/proj"))),
        ],
        Timestamp::from_epoch_millis(0),
    );

    let mut term = RTerminal::new(TestBackend::new(150, 42)).unwrap();
    term.draw(|f| app.render(f, Timestamp::from_epoch_millis(0)))
        .unwrap();
    assert!(
        !app.last_order.is_empty(),
        "render must have populated the reading order"
    );

    app.handle_action(Action::Nav(Direction::Next));
    assert!(app.selected.is_some());
    assert_eq!(app.selected.as_ref(), app.last_order.first());
}

#[test]
fn help_overlay_hides_the_footer() {
    let mut app = App::new();
    app.handle_action(Action::ToggleHelp);
    let mut term = RTerminal::new(TestBackend::new(80, 24)).unwrap();
    term.draw(|f| app.render(f, Timestamp::from_epoch_millis(0)))
        .unwrap();
    let buf = term.backend().buffer();
    let full: String = (0..24)
        .map(|y| (0..80).map(|x| buf[(x, y)].symbol()).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        !full.contains("j/k move"),
        "the R7.1 footer key bar must not be visible while the help overlay is open: {full}"
    );
}

#[test]
fn footer_shows_the_exact_literal_window_format_on_the_main_screen() {
    let mut app = App::new();
    app.apply_events(
        vec![SessionEvent::Snapshot(Box::new(snap("s1", "/tmp/proj")))],
        Timestamp::from_epoch_millis(0),
    );
    let mut term = RTerminal::new(TestBackend::new(80, 24)).unwrap();
    term.draw(|f| app.render(f, Timestamp::from_epoch_millis(0)))
        .unwrap();
    let buf = term.backend().buffer();
    let last_row: String = (0..80).map(|x| buf[(x, 23)].symbol()).collect();
    assert!(
        last_row.contains("window 15m \u{b7} 1 live \u{b7} 0 idle"),
        "footer row was: {last_row:?}"
    );
}

#[test]
fn window_key_changes_the_footer_on_the_very_next_frame() {
    let mut app = App::new();
    app.handle_action(Action::Window(super::super::window::WindowKey::ShowAll));
    let mut term = RTerminal::new(TestBackend::new(80, 24)).unwrap();
    term.draw(|f| app.render(f, Timestamp::from_epoch_millis(0)))
        .unwrap();
    let buf = term.backend().buffer();
    let last_row: String = (0..80).map(|x| buf[(x, 23)].symbol()).collect();
    assert!(
        last_row.contains("window all \u{b7}"),
        "footer row was: {last_row:?}"
    );
}

#[test]
fn native_quota_watch_snapshot_reaches_the_rendered_band() {
    let now = Timestamp::from_epoch_millis(0);
    let mut windows = HashMap::new();
    windows.insert(
        WindowKind::Session,
        QuotaWindow {
            used_percent: 42.0,
            resets_at: Some(
                chrono::Utc
                    .timestamp_millis_opt(3_780_000)
                    .single()
                    .unwrap(),
            ),
            period_seconds: 18_000,
            status: QuotaWindowStatus::Available,
        },
    );
    windows.insert(
        WindowKind::Weekly,
        QuotaWindow {
            used_percent: 27.0,
            resets_at: Some(
                chrono::Utc
                    .timestamp_millis_opt(126_000_000)
                    .single()
                    .unwrap(),
            ),
            period_seconds: 604_800,
            status: QuotaWindowStatus::Available,
        },
    );
    let quota = AccountQuota {
        account: Account {
            provider_id: "claude",
            account_key: "fixture-account".to_string(),
            label: None,
        },
        windows,
        state: RowState::Active,
        last_success_at: Some(chrono::Utc.timestamp_millis_opt(0).single().unwrap()),
    };
    let (sender, rx) = watch::channel(Vec::new());
    sender.send(vec![quota]).unwrap();

    let mut app = App::new();
    app.set_quota_rx(rx);
    let mut term = RTerminal::new(TestBackend::new(150, 24)).unwrap();
    term.draw(|f| app.render(f, now)).unwrap();

    let buffer = term.backend().buffer();
    let rendered: String = (0..24)
        .map(|y| {
            (0..150)
                .map(|x| buffer[(x, y)].symbol())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        rendered.contains("claude"),
        "quota account label is missing: {rendered}"
    );
    assert!(
        rendered.contains("42%"),
        "quota percentage is missing: {rendered}"
    );
    assert!(
        rendered.contains("5h"),
        "session quota label is missing: {rendered}"
    );
}

#[test]
fn refresh_quota_sends_on_the_channel_when_a_sender_is_set() {
    let mut app = App::new();
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    app.set_quota_refresh_tx(tx);

    app.handle_action(Action::RefreshQuota);

    assert_eq!(
        rx.try_recv(),
        Ok(()),
        "RefreshQuota must send a trigger when a sender is wired"
    );
}

#[test]
fn refresh_quota_is_a_silent_noop_with_no_sender_wired() {
    let mut app = App::new();
    // No set_quota_refresh_tx call — mirrors unit-test construction that
    // never wires the real scheduler channel.
    app.handle_action(Action::RefreshQuota);
    // No panic, no observable effect: the assertion is simply that the
    // line above didn't panic.
}

#[test]
fn subagent_reaches_render_with_a_claimed_nickname_not_the_raw_id() {
    // End-to-end smoke of AC9 through the actual App, not just
    // `LiveState` in isolation: a subagent snapshot arrives, gets
    // claimed by this task's wiring, and the render pipeline (T11) can
    // resolve a real nickname for it via T10's public claim map.
    let mut app = App::new();
    let parent = snap("parent-1", "/tmp/proj");
    let mut child = snap("very-long-native-child-session-id", "/tmp/proj");
    child.parent_id = Some(SessionId::new(HarnessKind("test"), "parent-1"));
    app.apply_events(
        vec![
            SessionEvent::Snapshot(Box::new(parent)),
            SessionEvent::Snapshot(Box::new(child.clone())),
        ],
        Timestamp::from_epoch_millis(0),
    );

    let nickname = app.live.naming().nickname_of(&child.session_id);
    assert!(
        nickname.is_some(),
        "subagent must be claimed by App's own wiring"
    );
}

// --- Close / reclaim a session (`interactions.md` R7.2).

fn two_tiles_selected_first() -> (App, RTerminal<TestBackend>, TileId) {
    let mut app = App::new();
    app.apply_events(
        vec![
            SessionEvent::Snapshot(Box::new(snap("s1", "/tmp/proj"))),
            SessionEvent::Snapshot(Box::new(snap("s2", "/tmp/proj"))),
        ],
        Timestamp::from_epoch_millis(0),
    );
    let mut term = RTerminal::new(TestBackend::new(150, 42)).unwrap();
    term.draw(|f| app.render(f, Timestamp::from_epoch_millis(0)))
        .unwrap();
    assert_eq!(app.last_order.len(), 2, "both running sessions must tile");
    app.handle_action(Action::Nav(Direction::Next));
    let selected = app.selected.clone().expect("a tile is selected");
    (app, term, selected)
}

#[test]
fn closing_the_selected_session_removes_its_tile_and_reclaims_the_space() {
    let (mut app, mut term, closed) = two_tiles_selected_first();
    app.handle_action(Action::CloseSelected);
    term.draw(|f| app.render(f, Timestamp::from_epoch_millis(0)))
        .unwrap();
    assert!(
        !app.last_order.contains(&closed),
        "the closed tile must be gone from the render"
    );
    assert_eq!(
        app.last_order.len(),
        1,
        "the dismissed tile's space is reclaimed for the remaining one"
    );
}

#[test]
fn a_dismissed_session_reappears_on_its_next_snapshot_change() {
    let (mut app, mut term, closed) = two_tiles_selected_first();
    app.handle_action(Action::CloseSelected);
    term.draw(|f| app.render(f, Timestamp::from_epoch_millis(0)))
        .unwrap();
    assert!(!app.last_order.contains(&closed), "dismissed right after x");

    // Any snapshot change un-dismisses (the user's chosen rule). Send a
    // real content change for both sessions; only the dismissed one was
    // held out, and it must come back.
    let mut a = snap("s1", "/tmp/proj");
    a.current_action = Some("editing: a.rs".into());
    let mut b = snap("s2", "/tmp/proj");
    b.current_action = Some("editing: b.rs".into());
    app.apply_events(
        vec![
            SessionEvent::Snapshot(Box::new(a)),
            SessionEvent::Snapshot(Box::new(b)),
        ],
        Timestamp::from_epoch_millis(1_000),
    );
    term.draw(|f| app.render(f, Timestamp::from_epoch_millis(1_000)))
        .unwrap();
    assert!(
        app.last_order.contains(&closed),
        "a snapshot change must bring the dismissed tile back"
    );
    assert_eq!(app.last_order.len(), 2);
}

// --- T01c dismissal non-regression (`tasks/2026-09-10-liveness-lease/
// contracts/T01c-attention-honesty.md`'s required acceptance item): unlike
// T01b's corrective-publication shape (a real `apply_events` call carrying a
// republished snapshot), T01c's `MAX_LIFETIME`-driven demotion produces NO
// publication at all -- it is a pure render-time transform inside
// `shell::reclassify`, called from `App::render`, never touching `self.live`
// or `differs_ignoring_last_updated` (private to `apply_events`).

#[test]
fn a_dismissed_session_stays_dismissed_through_its_lease_expiry() {
    let (mut app, mut term, closed) = two_tiles_selected_first();
    app.handle_action(Action::CloseSelected);
    term.draw(|f| app.render(f, Timestamp::from_epoch_millis(0)))
        .unwrap();
    assert!(!app.last_order.contains(&closed), "dismissed right after x");

    // Advance far past MAX_LIFETIME_MILLIS (45 min) and render again -- no
    // `apply_events` call happens in between (the only call in this whole
    // test is the one inside `two_tiles_selected_first`, before dismissal),
    // so `differs_ignoring_last_updated` is structurally never invoked for
    // this expiry: only the render-time `reclassify` lease demotion
    // (Running -> Idle) fires, and it never writes back to `self.live`.
    let far_future = Timestamp::from_epoch_millis(8 * 3_600_000); // 8 hours
    term.draw(|f| app.render(f, far_future)).unwrap();
    assert!(
        !app.last_order.contains(&closed),
        "a dismissed tile must stay dismissed through its own lease's render-time expiry -- \
         reclassify's MAX_LIFETIME demotion must never un-dismiss a tile, since it never calls \
         apply_events/differs_ignoring_last_updated at all"
    );
}

#[test]
fn the_left_stripe_reaches_the_box_bottom_interior_row() {
    // Regression for the H1 bottom-gap: the thick left stripe `▌` used to
    // stop one row above the box's last interior row, which then showed the
    // dim box side `│` instead. After the fix the stripe reaches the row
    // just above the bottom corner `╰`, and never overwrites the corner.
    let mut app = App::new();
    app.apply_events(
        vec![SessionEvent::Snapshot(Box::new(snap("s1", "/tmp/proj")))],
        Timestamp::from_epoch_millis(0),
    );
    let (w, h) = (50u16, 16u16);
    let mut term = RTerminal::new(TestBackend::new(w, h)).unwrap();
    term.draw(|f| app.render(f, Timestamp::from_epoch_millis(0)))
        .unwrap();
    let buf = term.backend().buffer();
    // Find the box's bottom-left rounded corner `╰` (U+2570).
    let mut corner = None;
    for y in 0..h {
        for x in 0..w {
            if buf[(x, y)].symbol() == "\u{2570}" {
                corner = Some((x, y));
            }
        }
    }
    let (bc, by) = corner.expect("box bottom-left corner not found");
    assert!(by >= 1, "corner can't be on the first row");
    assert_eq!(
        buf[(bc, by - 1)].symbol(),
        "\u{258c}",
        "the last interior row (just above the `╰` corner) must be the stripe, not a bare box side"
    );
    assert_eq!(
        buf[(bc, by)].symbol(),
        "\u{2570}",
        "the stripe must not overwrite the box's bottom corner"
    );
}

#[test]
fn close_with_no_selection_is_a_harmless_noop() {
    let mut app = App::new();
    // Nothing selected yet: pressing x must not panic or dismiss anything.
    app.handle_action(Action::CloseSelected);
    assert!(app.dismissed.is_empty());
}

// --- Activity sparkline (`tasks/2026-09-06-dashboard-activity-sparkline
// .design.md` §2, §3, §5).

#[test]
fn resending_the_same_snapshot_with_only_a_newer_last_updated_records_nothing() {
    let mut app = App::new();
    let t0 = Timestamp::from_epoch_millis(0);
    app.apply_events(
        vec![SessionEvent::Snapshot(Box::new(snap("s1", "/tmp/proj")))],
        t0,
    );
    let id = SessionId::new(HarnessKind("test"), "s1");

    // The OpenCode reconcile sweep's exact shape: identical content, a
    // fresh `last_updated` only.
    let mut resend = snap("s1", "/tmp/proj");
    let t1 = Timestamp::from_epoch_millis(5_000);
    resend.last_updated = t1;
    app.apply_events(vec![SessionEvent::Snapshot(Box::new(resend))], t1);

    let total: u32 = app.activity.counts(&id, t1).iter().map(|&c| c as u32).sum();
    assert_eq!(
        total, 1,
        "only the original arrival (a new session) should have recorded — the resend must not"
    );
}

#[test]
fn a_snapshot_with_a_changed_current_action_records_one_change() {
    let mut app = App::new();
    let t0 = Timestamp::from_epoch_millis(0);
    app.apply_events(
        vec![SessionEvent::Snapshot(Box::new(snap("s1", "/tmp/proj")))],
        t0,
    );
    let id = SessionId::new(HarnessKind("test"), "s1");

    let mut changed = snap("s1", "/tmp/proj");
    changed.current_action = Some("editing: foo.rs".into());
    let t1 = Timestamp::from_epoch_millis(5_000);
    app.apply_events(vec![SessionEvent::Snapshot(Box::new(changed))], t1);

    let total: u32 = app.activity.counts(&id, t1).iter().map(|&c| c as u32).sum();
    assert_eq!(
        total, 2,
        "the initial arrival plus the real content change must both record"
    );
}

#[test]
fn parent_fold_sums_its_own_change_plus_its_childs() {
    let mut app = App::new();
    let t0 = Timestamp::from_epoch_millis(0);
    let parent = snap("parent-1", "/tmp/proj");
    let mut child = snap("child-1", "/tmp/proj");
    child.parent_id = Some(SessionId::new(HarnessKind("test"), "parent-1"));

    // Parent's only change (its arrival) plus the child's first change
    // (its arrival), same bucket.
    app.apply_events(
        vec![
            SessionEvent::Snapshot(Box::new(parent.clone())),
            SessionEvent::Snapshot(Box::new(child.clone())),
        ],
        t0,
    );
    // Child's second change, still the same bucket — parent untouched.
    let mut child2 = child.clone();
    child2.current_action = Some("editing: b.rs".into());
    app.apply_events(vec![SessionEvent::Snapshot(Box::new(child2.clone()))], t0);

    let sessions = vec![parent.clone(), child2.clone()];
    let folded = fold_activity(&sessions, &app.activity, t0);
    let parent_cells = folded
        .get(&parent.session_id)
        .expect("parent must have a folded entry");
    let newest = parent_cells[BUCKETS - 1];
    assert_eq!(
        (newest.own, newest.subs),
        (1, 2),
        "parent's own 1 change and its child's 2 changes must land in the newest bucket, kept separate: {newest:?}"
    );
    assert_eq!(
        newest.total(),
        3,
        "the newest bucket's total must still be the sum of both sources: {newest:?}"
    );
}
