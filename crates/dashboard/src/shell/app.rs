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

use std::collections::{HashMap, HashSet};
use std::io;
use std::time::{Duration, Instant};

use ratatui::crossterm::event::{self, Event, KeyEventKind};
use ratatui::Frame;
use tokio::sync::mpsc::{self, UnboundedReceiver};
use tokio::sync::watch;

use crate::adapter::SessionEvent;
use crate::health::{HealthReceiver, HealthSnapshot};
use crate::mosaic;
use crate::mosaic::QuotaWindowMode;
use crate::quota::model::AccountQuota;
use crate::snapshot::{AttentionState, NeedsKind, SessionId, SessionSnapshot, Timestamp};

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

/// The faster poll used only while a waiting tile is on screen (see
/// [`App::fast_frames`]) so its Knight-Rider stripe scan animates smoothly
/// (~20fps) instead of stepping at [`TICK`]'s 4fps. The running spinner is
/// unaffected — it advances off the 250ms-quantized `tick`, not the redraw
/// count, so it keeps its cadence at either poll rate.
const FAST_TICK: Duration = Duration::from_millis(50);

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
    /// Latest native scheduler snapshot. `None` keeps unit-test construction
    /// practical; production wires the receiver through [`run`].
    quota_rx: Option<watch::Receiver<Vec<AccountQuota>>>,
    /// The scheduler's manual-refresh trigger (`r`, `interactions.md`
    /// R8.2). `None` keeps unit-test construction practical, same as
    /// `quota_rx`; production wires it through [`run`].
    quota_refresh_tx: Option<mpsc::UnboundedSender<()>>,
    /// Latest process/ingress observations used to derive the header health
    /// group. `None` keeps render-focused tests independent of health wiring.
    health_rx: Option<HealthReceiver>,
    /// The quota band's session/weekly toggle (`w`, native-quota T06,
    /// design §6 Render layer contract R10) — one flag for the whole band,
    /// not per-row. Defaults to `Session` (design §1: "a live 5h-session
    /// bar by default, toggleable to a weekly bar").
    quota_mode: QuotaWindowMode,
    /// Set by [`render`] each frame: `true` when at least one waiting
    /// (`NeedsYou`, non-`Permission`) session is live, so its animated
    /// stripe needs [`FAST_TICK`] redraws. Read by [`poll_interval`] right
    /// after the draw that set it.
    fast_frames: bool,
    /// Sessions the user dismissed with `x` (`interactions.md` R7.2), held
    /// out of the render to reclaim their space. A session leaves this set
    /// — reappearing — on its next snapshot change (`apply_events`).
    /// In-memory only; nothing is written to disk and nothing survives a
    /// restart.
    dismissed: HashSet<SessionId>,
    /// Last frame's map from a navigable tile's identity ([`TileId`]:
    /// project index + per-project nickname) to the [`SessionId`] it drew,
    /// rebuilt every [`render`] from the `DrawReport`. Turns the selection
    /// into the stable id [`Action::CloseSelected`] needs to dismiss, since
    /// a nickname alone is unique only within a project.
    tile_sessions: HashMap<TileId, SessionId>,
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
            quota_refresh_tx: None,
            health_rx: None,
            quota_mode: QuotaWindowMode::default(),
            fast_frames: false,
            dismissed: HashSet::new(),
            tile_sessions: HashMap::new(),
        }
    }

    /// The poll timeout for the loop's next wait: [`FAST_TICK`] while a
    /// waiting tile's stripe is animating, else [`TICK`]. Read once per
    /// iteration, right after the [`render`] that recomputed
    /// [`fast_frames`].
    pub fn poll_interval(&self) -> Duration {
        if self.fast_frames {
            FAST_TICK
        } else {
            TICK
        }
    }

    /// Wires the native scheduler's snapshot receiver into the app. A
    /// separate setter keeps `App::new()` useful for render-focused tests.
    pub fn set_quota_rx(&mut self, rx: watch::Receiver<Vec<AccountQuota>>) {
        self.quota_rx = Some(rx);
    }

    /// Wires the native scheduler's manual-refresh trigger sender into the
    /// app. A separate setter keeps `App::new()` useful for tests that
    /// don't care about the `r` key.
    pub fn set_quota_refresh_tx(&mut self, tx: mpsc::UnboundedSender<()>) {
        self.quota_refresh_tx = Some(tx);
    }

    /// Wires the health observation receiver into the app. Tests may omit it
    /// to exercise the header's no-health fallback.
    pub fn set_health_rx(&mut self, rx: HealthReceiver) {
        self.health_rx = Some(rx);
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
                    None => {
                        self.activity.record(&new.session_id, now);
                        // A brand-new session is activity: un-dismiss it
                        // (R7.2 — a dismissed tile reappears on its next
                        // snapshot change).
                        self.dismissed.remove(&new.session_id);
                    }
                    Some(old) => {
                        if differs_ignoring_last_updated(old, new) {
                            self.activity.record(&new.session_id, now);
                            self.dismissed.remove(&new.session_id);
                        }
                    }
                },
                SessionEvent::Gone(id) => {
                    self.activity.forget(id);
                    self.dismissed.remove(id);
                }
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
            Action::RefreshQuota => {
                // A gone scheduler task (send error) is tolerated silently,
                // same as this crate's other best-effort channel sends —
                // there's nothing useful to do about it from the shell.
                if let Some(tx) = &self.quota_refresh_tx {
                    let _ = tx.send(());
                }
            }
            Action::CloseSelected => {
                // R7.2: dismiss the selected tile's session so its space is
                // reclaimed. Resolve the selection (project-index +
                // per-project nickname) to the one stable `SessionId` it
                // stood for last frame, then step selection onward so the
                // cursor doesn't sit on the tile that's about to vanish.
                // Un-dismissal happens in `apply_events` on the session's
                // next snapshot change — dismissal is not a delete.
                if let Some(sel) = &self.selected {
                    if let Some(sid) = self.tile_sessions.get(sel).cloned() {
                        self.dismissed.insert(sid);
                        self.selected = nav::step(
                            &self.last_order,
                            self.selected.as_ref(),
                            nav::Direction::Next,
                        );
                    }
                }
            }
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
            // draw on top of the mosaic. The static overlay never
            // animates, so drop back to the slow poll.
            self.fast_frames = false;
            help::draw(f, area);
            return;
        }

        let window = self.window.as_window();
        let mut live_sessions = reclassify(self.live.snapshots(), now, window);
        // R7.2: hold dismissed sessions out of the render to reclaim their
        // space. A dismissed session's own subagent rows would otherwise be
        // orphaned into top-level tiles, so drop a session whose parent is
        // dismissed too (one level — a running parent with live subagents
        // is churning activity and un-dismisses itself within a frame
        // anyway, so deeper nesting isn't worth tracking here).
        if !self.dismissed.is_empty() {
            live_sessions.retain(|s| {
                !self.dismissed.contains(&s.session_id)
                    && !s
                        .parent_id
                        .as_ref()
                        .is_some_and(|p| self.dismissed.contains(p))
            });
        }
        // Drive the loop's poll rate: a live waiting session (NeedsYou,
        // non-Permission) means an animated Knight-Rider stripe is on
        // screen and wants FAST_TICK redraws. Permission/Running/Idle
        // stripes are static, so they don't.
        self.fast_frames = live_sessions.iter().any(|s| {
            matches!(
                s.attention,
                AttentionState::NeedsYou {
                    kind: NeedsKind::Nudge | NeedsKind::Question,
                    ..
                }
            )
        });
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
        // Clone the latest watch snapshot so the render borrow ends before
        // the mosaic call and the band always reflects scheduler updates.
        let quotas = self
            .quota_rx
            .as_ref()
            .map(|rx| rx.borrow().clone())
            // FALLBACK-OK: M2 plan §4 — tests without a wired receiver render
            // an empty quota band.
            .unwrap_or_default();
        let health = self
            .health_rx
            .as_ref()
            .map(|rx| {
                let raw = *rx.borrow();
                HealthSnapshot::derive(&raw, Instant::now())
            });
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
            health.as_ref(),
        );

        self.last_order = nav::reading_order(&report);
        // Rebuild the tile -> session map from the same report, so a later
        // `CloseSelected` resolves the selection to the exact session it
        // drew this frame (R7.2). Only non-dropped tiles are navigable, so
        // only they can be selected and dismissed.
        self.tile_sessions = report
            .regions
            .iter()
            .flat_map(|region| {
                region.tiles.iter().filter(|t| !t.dropped).map(move |t| {
                    (
                        TileId {
                            project_idx: region.project_idx,
                            nick: t.session_nick.clone(),
                        },
                        t.session_id.clone(),
                    )
                })
            })
            .collect();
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
    quota_rx: watch::Receiver<Vec<AccountQuota>>,
    quota_refresh_tx: mpsc::UnboundedSender<()>,
    health_rx: crate::health::HealthReceiver,
) -> io::Result<()> {
    super::terminal::install_panic_hook();
    let (_guard, mut terminal) = TerminalGuard::enter()?;
    let mut app = App::new();
    app.set_quota_rx(quota_rx);
    app.set_quota_refresh_tx(quota_refresh_tx);
    app.set_health_rx(health_rx);

    loop {
        let now = Timestamp::now();
        app.apply_events(drain(&mut rx), now);

        terminal.draw(|f| app.render(f, now))?;

        if app.should_quit() {
            return Ok(());
        }

        if event::poll(app.poll_interval())? {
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
