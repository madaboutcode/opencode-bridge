//! The event loop and top-level app state — window value, selection,
//! help-overlay-open flag (T12 contract's "owns" list). [`run`] is this
//! crate's entry point, called from `main.rs` once the opencode adapter is
//! already paired and running.
//!
//! [`run`] is deliberately synchronous, not `async`: `dashboard`'s `main`
//! spawns the adapter's own async work (`HarnessAdapter::run`, which
//! internally does its own `tokio::spawn`) once, before calling this
//! function, and that work keeps progressing on the tokio runtime's other
//! worker threads while this function blocks its calling thread inside
//! crossterm's own `event::poll`/`event::read` — the classic ratatui event
//! loop shape. That sidesteps bridging a blocking terminal-input API into
//! an async `select!` for no benefit this task needs; see this task's
//! report.

use std::collections::HashMap;
use std::io;
use std::time::Duration;

use ratatui::crossterm::event::{self, Event, KeyEventKind};
use ratatui::Frame;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::sync::watch;

use crate::adapter::SessionEvent;
use crate::mosaic;
use crate::mosaic::QuotaWindowMode;
use crate::quota::model::AccountQuota;
use crate::quota::ProviderQuota;
use crate::snapshot::{SessionId, SessionSnapshot, Timestamp};

use super::activity::{ActivityLog, BUCKETS};
use super::help;
use super::keys::{self, Action};
use super::live::LiveState;
use super::nav::{self, TileId};
use super::reclassify::reclassify;
use super::terminal::TerminalGuard;
use super::window::WindowState;

/// ~250ms responsiveness (`overview.md` R2) without busy-waiting: each loop
/// iteration blocks in `event::poll` for at most this long, then always
/// redraws (elapsed-time strings need to advance even with no keypress).
const TICK: Duration = Duration::from_millis(250);

pub struct App {
    live: LiveState,
    window: WindowState,
    help_open: bool,
    selected: Option<TileId>,
    last_order: Vec<TileId>,
    should_quit: bool,
    /// Owned across the whole session so real frames actually benefit from
    /// `layout.md` R5.4's reflow gate (point 6) — a fresh cache per call
    /// would be equivalent to always recomputing the squarify geometry.
    render_caches: mosaic::RenderCaches,
    /// Per-session rolling change counts feeding the tile sparkline
    /// (`tasks/2026-09-06-dashboard-activity-sparkline.design.md`).
    activity: ActivityLog,
    /// Quota band data source (`tasks/2026-09-06-dashboard-quota-band.
    /// design.md` §1/§2). `None` until [`App::set_quota_rx`] is called
    /// (no OpenQuota cache path was available) or until the poller's first
    /// read completes.
    ///
    /// **Transitional (native-quota T06):** `render` below no longer reads
    /// this field. `mosaic::draw`'s `quotas` parameter switched from the
    /// old `ProviderQuota` (this field's own shape, read from OpenQuota's
    /// SQLite cache) to `AccountQuota` (`quota::model`, T01) per the
    /// native-quota design's Render layer contract — the two shapes don't
    /// convert into each other meaningfully (`AccountQuota` carries a real
    /// `RowState`/`last_success_at` this old poller never produced), so
    /// this task doesn't invent a lossy bridge between them. The field, the
    /// poller wiring in `main.rs`, and [`App::set_quota_rx`] all stay in
    /// place — removing the old `quota`/`store.rs` reader entirely is the
    /// native-quota run's M2 integration milestone, which also wires a real
    /// `watch::Receiver<Vec<AccountQuota>>` from the new scheduler (T05) in
    /// its place. Until that lands, the quota band renders with zero rows
    /// (a known, honest gap called out in this task's own report, not a
    /// silent regression) rather than one showing fabricated `RowState`s
    /// for data that was never actually run through the new state machine.
    #[allow(dead_code)]
    quota_rx: Option<watch::Receiver<Option<Vec<ProviderQuota>>>>,
    /// The quota band's session/weekly toggle (`w`, native-quota T06,
    /// design §6 Render layer contract R10) — one flag for the whole band,
    /// not per-row. Defaults to `Session` (design §1: "a live 5h-session
    /// bar by default, toggleable to a weekly bar").
    quota_mode: QuotaWindowMode,
}

impl Default for App {
    fn default() -> Self {
        Self::new()
    }
}

impl App {
    pub fn new() -> Self {
        Self {
            live: LiveState::new(),
            window: WindowState::new(),
            help_open: false,
            selected: None,
            last_order: Vec::new(),
            should_quit: false,
            render_caches: mosaic::RenderCaches::new(),
            activity: ActivityLog::new(),
            quota_rx: None,
            quota_mode: QuotaWindowMode::default(),
        }
    }

    /// Wires the quota-band poller's receiver (`crate::quota::spawn_poller`)
    /// into the app. Called once, from `main.rs`, right after the poller is
    /// started — a separate setter rather than a `App::new()` parameter so
    /// `main.rs` can skip the call entirely when `quota::default_db_path()`
    /// finds no `$HOME`, leaving the band permanently absent instead of
    /// threading an `Option` through every other `App::new()` call site
    /// (tests included).
    pub fn set_quota_rx(&mut self, rx: watch::Receiver<Option<Vec<ProviderQuota>>>) {
        self.quota_rx = Some(rx);
    }

    pub fn should_quit(&self) -> bool {
        self.should_quit
    }

    /// Records activity (design §2) before handing `events` to `live`: a
    /// new session, or a snapshot whose content differs from the stored
    /// one ignoring `last_updated`, counts as one change; a `Gone`
    /// tombstone drops the session's history. `now` is the loop's clock
    /// reading for this wake-up (`run`'s `Timestamp::now()` call), not
    /// re-read here — every event in one batch shares the same instant.
    pub fn apply_events(&mut self, events: Vec<SessionEvent>, now: Timestamp) {
        for event in &events {
            match event {
                SessionEvent::Snapshot(new) => match self.live.get(&new.session_id) {
                    None => self.activity.record(&new.session_id, now),
                    Some(old) => {
                        if differs_ignoring_last_updated(old, new) {
                            self.activity.record(&new.session_id, now);
                        }
                    }
                },
                SessionEvent::Gone(id) => self.activity.forget(id),
            }
        }
        if !events.is_empty() {
            self.live.apply_events(events);
        }
    }

    pub fn handle_action(&mut self, action: Action) {
        match action {
            Action::Quit => {
                // R7.1: q/Esc close the help overlay if it's open, and only
                // quit the process from the bare main screen — there's no
                // zoom view in v1 for "back" to mean anything else.
                if self.help_open {
                    self.help_open = false;
                } else {
                    self.should_quit = true;
                }
            }
            Action::ToggleHelp => self.help_open = !self.help_open,
            Action::Nav(dir) => {
                self.selected = nav::step(&self.last_order, self.selected.as_ref(), dir);
            }
            Action::Window(key) => self.window.apply(key),
            Action::ToggleQuotaMode => self.quota_mode = self.quota_mode.toggled(),
            Action::Noop => {}
        }
    }

    /// Draws one frame. `now` is read fresh by the caller on every call —
    /// never cached — so elapsed-time strings and the R3 active/idle split
    /// are always current.
    pub fn render(&mut self, f: &mut Frame, now: Timestamp) {
        let area = f.area();
        if self.help_open {
            // R7.1: "footer hidden while the overlay is open... the
            // overlay replaces it" — replace the whole screen rather than
            // draw on top of the mosaic.
            help::draw(f, area);
            return;
        }

        let window = self.window.as_window();
        let live_sessions = reclassify(self.live.snapshots(), now, window);
        let activity = fold_activity(&live_sessions, &self.activity, now);

        // `mosaic::draw` draws its own selection highlight and its own
        // key-bar footer inline, so there's no post-hoc overlay step here
        // the way a two-pass render (draw, then overlay selection/footer
        // on top) would need.
        let window_label = match window {
            super::window::Window::Minutes(m) => format!("{m}m"),
            super::window::Window::All => "all".to_string(),
        };
        let selected = self.selected.as_ref().map(|sel| mosaic::SelectedTile {
            project_idx: sel.project_idx,
            nick: sel.nick.clone(),
        });
        // The quota band's latest rows. Transitional (see `quota_rx`'s own
        // doc comment): always empty until the native-quota run's M2
        // integration milestone wires a real `Vec<AccountQuota>` source
        // (T05's scheduler) in place of the old OpenQuota-cache poller,
        // whose `ProviderQuota` rows no longer match what `mosaic::draw`
        // consumes.
        let quotas: Vec<AccountQuota> = Vec::new();
        let report = mosaic::draw(
            f,
            area,
            &live_sessions,
            self.live.naming(),
            now,
            self.window.minutes(),
            &window_label,
            selected.as_ref(),
            &mut self.render_caches,
            &activity,
            &quotas,
            self.quota_mode,
        );

        self.last_order = nav::reading_order(&report);
    }
}

/// `true` when `new` is a real change against `old`, `last_updated`
/// excluded — the OpenCode reconcile sweep re-emits every unchanged
/// session every 60s with a fresh `last_updated`, and that resend must not
/// count as activity (design §2, requirements R2).
fn differs_ignoring_last_updated(old: &SessionSnapshot, new: &SessionSnapshot) -> bool {
    let mut old_aligned = old.clone();
    old_aligned.last_updated = new.last_updated;
    &old_aligned != new
}

/// Builds the render-time activity map (design §3): one entry per
/// top-level session in `sessions`, each cell keeping its own bucket
/// count and the element-wise saturating sum of every child's (any
/// session whose `parent_id` is this session, regardless of the child's
/// own state) separately — `ActivityCell::own`/`::subs` rather than one
/// summed number (2026-09-06 follow-up: the sparkline now colours a cell
/// by which source did most of the work, so the split has to survive
/// past this fold). `ActivityCell::total()` is what a parent shown
/// Running only because of a running child (R6) reads on the sparkline —
/// summing both sources still means that parent never reads as stalled.
fn fold_activity(
    sessions: &[SessionSnapshot],
    activity: &ActivityLog,
    now: Timestamp,
) -> HashMap<SessionId, [mosaic::ActivityCell; BUCKETS]> {
    let mut result: HashMap<SessionId, [mosaic::ActivityCell; BUCKETS]> = HashMap::new();
    for s in sessions {
        if s.parent_id.is_none() {
            let own = activity.counts(&s.session_id, now);
            let mut cells = [mosaic::ActivityCell::default(); BUCKETS];
            for (cell, &n) in cells.iter_mut().zip(own.iter()) {
                cell.own = n;
            }
            result.insert(s.session_id.clone(), cells);
        }
    }
    for s in sessions {
        if let Some(parent) = &s.parent_id {
            if let Some(cells) = result.get_mut(parent) {
                let child = activity.counts(&s.session_id, now);
                for (cell, &n) in cells.iter_mut().zip(child.iter()) {
                    cell.subs = cell.subs.saturating_add(n);
                }
            }
        }
    }
    result
}

/// Drains everything currently queued on `rx` without blocking. Called
/// once per wake-up (`run`'s loop) so a burst of events — the adapter's
/// initial reconcile sweep, or several tombstones firing back to back — is
/// applied as a single `LiveState::apply_events` batch; see that
/// function's doc comment for why batching matters for AC9's
/// claim-order guarantee.
fn drain(rx: &mut UnboundedReceiver<SessionEvent>) -> Vec<SessionEvent> {
    let mut events = Vec::new();
    while let Ok(event) = rx.try_recv() {
        events.push(event);
    }
    events
}

/// `dashboard`'s main loop (`overview.md` R2). Takes over the terminal,
/// then alternates: apply whatever adapter events arrived, redraw, wait up
/// to [`TICK`] for the next keypress/resize. Returns once the user quits —
/// by the time this returns, the terminal is already restored (this
/// function's own `TerminalGuard` was dropped at the end of its scope).
pub fn run(
    mut rx: UnboundedReceiver<SessionEvent>,
    quota_rx: Option<watch::Receiver<Option<Vec<ProviderQuota>>>>,
) -> io::Result<()> {
    super::terminal::install_panic_hook();
    let (_guard, mut terminal) = TerminalGuard::enter()?;
    let mut app = App::new();
    if let Some(quota_rx) = quota_rx {
        app.set_quota_rx(quota_rx);
    }

    loop {
        let now = Timestamp::now();
        app.apply_events(drain(&mut rx), now);

        terminal.draw(|f| app.render(f, now))?;

        if app.should_quit() {
            return Ok(());
        }

        if event::poll(TICK)? {
            if let Event::Key(key) = event::read()? {
                if key.kind == KeyEventKind::Press {
                    let action = keys::map_key(key, app.help_open);
                    app.handle_action(action);
                }
            }
            // Event::Resize and anything else: nothing to do explicitly —
            // `Terminal::draw` re-reads the backend's real size on every
            // call (R2's "resize is handled"). This arm exists so `poll`
            // waking for a resize isn't treated as "nothing happened."
        }
    }
}

#[cfg(test)]
#[path = "app_tests.rs"]
mod tests;
