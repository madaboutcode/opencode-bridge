//! The Mosaic layout and card rendering — `docs/specs/dashboard/layout.md`
//! (R5-R5.11, R9-R9.2) and `docs/specs/dashboard/visuals.md` (R6,
//! R6.1-R6.3, R6.7, R6.8's display side), rendered per
//! `tasks/2026-09-06-dashboard-ux-redesign.design.md`'s "Chosen direction":
//! a rounded-box project frame, session blocks with tree-connector rows,
//! and identity-hue project names.
//!
//! Reads only `crate::snapshot`'s and `crate::naming`'s public surface —
//! no opencode wire type, no harness-specific knowledge anywhere in this
//! module (T11 contract, acceptance criterion 6).
//!
//! Module layout:
//! - [`squarify`] — the treemap algorithm itself, untouched.
//! - [`view`] — turns real snapshot/naming data into the render-time model
//!   the rest of this module consumes.
//! - [`layout`] — geometry: project regions, session tiles, idle row,
//!   R5.6's tile cap, R9.2's degrade hierarchy.
//! - [`palette`] — Tokyo Night colors and per-state color/glyph mapping.
//! - [`text`] — small text-formatting helpers shared by [`block`]/[`frame`].
//! - [`report`] — the render-evidence types [`draw`] hands back.
//! - [`frame`] — the project frame border and per-tile dispatch.
//! - [`block`] — one session block's content, drawn inside a tile.
//! - [`draw`] below is this module's public entry point, called once per
//!   frame from `shell::app::App::render`.

mod block;
pub mod fixtures;
mod frame;
pub mod layout;
pub mod palette;
pub mod quota_band;
pub mod report;
pub mod squarify;
mod text;
pub mod view;

use std::collections::HashMap;

use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Block;
use ratatui::Frame;

pub use layout::LayoutCache;
pub use report::DrawReport;
use report::{AggregateReport, EmptyStateReport, HeaderCounts};
use text::truncate_ellipsis;
use view::{ProjectView, State};

use crate::health::{ClaudeState, HealthSnapshot, OmpState, OpencodeState};
use crate::naming::NamingClaimMap;
use crate::quota::model::AccountQuota;
use crate::snapshot::{SessionId, SessionSnapshot, Timestamp};

pub use quota_band::WindowMode as QuotaWindowMode;

/// The sparkline's fixed cell count (design §1/§3's `[u8; 12]` shared with
/// `shell::activity::BUCKETS`, duplicated here rather than imported so this
/// module keeps its existing layering rule of never depending on
/// `crate::shell` — see [`SelectedTile`]'s doc comment for the same rule
/// applied to tile selection).
pub const ACTIVITY_BUCKETS: usize = 12;

/// One sparkline bucket's change count, split by who made the change
/// (2026-09-06 follow-up to the sparkline design: the cell's height still
/// comes from [`total`](ActivityCell::total), but its colour now depends
/// on which of `own`/`subs` did most of the work in that 20s bucket —
/// see `palette::spark_glyph`). `own` is changes to the session itself;
/// `subs` is the saturating sum of every direct subagent's changes in the
/// same bucket (`shell::app::fold_activity`).
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct ActivityCell {
    pub own: u8,
    pub subs: u8,
}

impl ActivityCell {
    /// Total changes in the bucket, saturating — the same value the
    /// sparkline's bar height was computed from before this split, now
    /// just the sum of the two sources instead of one stored number.
    pub fn total(self) -> u8 {
        self.own.saturating_add(self.subs)
    }
}

/// The one per-session render cache `shell::app::App` owns across frames.
/// A thin wrapper (rather than handing `LayoutCache` straight to [`draw`])
/// so a second cache can be added later without growing [`draw`]'s own
/// argument list (clippy's `too_many_arguments` — it's already at 8).
#[derive(Default)]
pub struct RenderCaches {
    pub layout: LayoutCache,
}

impl RenderCaches {
    pub fn new() -> Self {
        Self::default()
    }
}

/// Identifies the tile `shell::app::App` wants drawn with the orange
/// selection treatment. Mirrors `shell::nav::TileId` (project index plus
/// display nickname — the same "enough to recognize the same tile frame
/// to frame" reasoning that struct's own doc comment gives) without this
/// module depending on `crate::shell`: the existing layering has `shell`
/// depend on `mosaic`, never the other way. `App` builds one of these from
/// its own `TileId` right before calling [`draw`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SelectedTile {
    pub project_idx: usize,
    pub nick: String,
}

/// Entry point, called from `shell::app::App::render` once per frame.
///
/// `now` drives every elapsed-time string and the running-glyph animation
/// tick, computed fresh on every call — nothing here is cached across
/// frames. `window_minutes` is `overview.md` R3's active-window setting,
/// owned by the shell, not this module; it's used only for R9's
/// empty-state copy. `window_label` is the footer's `window 15m`/
/// `window all` text, which the shell already computes from the same
/// setting. `selected` draws the orange selection highlight inline.
///
/// `caches.layout` gates the one thing that *is* cacheable across frames:
/// the squarify geometry itself (`layout.md` R5.4, as revised — point 6).
/// Every call still rebuilds `ProjectView`/tile content fresh from
/// `sessions`; the cache only decides whether `layout::layout_body`
/// actually reruns or hands back the Rects it computed last time. Pass a
/// fresh `RenderCaches::new()` for a one-shot render (tests, the
/// `mosaic_dump` example); `shell::app::App` owns one across the whole
/// session so real frames benefit from it.
#[allow(clippy::too_many_arguments)]
pub fn draw(
    f: &mut Frame,
    area: Rect,
    sessions: &[SessionSnapshot],
    naming: &NamingClaimMap,
    now: Timestamp,
    window_minutes: u32,
    window_label: &str,
    selected: Option<&SelectedTile>,
    caches: &mut RenderCaches,
    activity: &HashMap<SessionId, [ActivityCell; ACTIVITY_BUCKETS]>,
    quotas: &[AccountQuota],
    quota_mode: QuotaWindowMode,
    health: Option<&HealthSnapshot>,
) -> DrawReport {
    let layout_cache = &mut caches.layout;
    f.render_widget(Block::new().style(Style::new().bg(palette::GUTTER)), area);

    // R9.1: below the minimum viewport, draw nothing else — no quota band
    // either; there isn't room for the mosaic itself at this size, let
    // alone a band above its footer.
    if area.width < layout::VIEWPORT_MIN_W || area.height < layout::VIEWPORT_MIN_H {
        draw_too_small(f, area);
        return DrawReport {
            too_small: true,
            empty_state: None,
            header: HeaderCounts::default(),
            hidden_projects: vec![],
            aggregate: None,
            regions: vec![],
        };
    }

    let header_rect = Rect {
        x: area.x,
        y: area.y,
        width: area.width,
        height: 1,
    };
    let footer_rect = Rect {
        x: area.x,
        y: area.y + area.height - 1,
        width: area.width,
        height: 1,
    };
    // The quota band (`tasks/2026-09-06-dashboard-quota-band.design.md`
    // §2) sits between the body and the footer, full width. `band_height`
    // is 0 (no rows reserved, body gets the space back) whenever
    // `quota_band::height` says the band should be hidden — no providers,
    // or too narrow to show even the minimal `5h`-only form.
    let band_height = quota_band::height(area.width, quotas).min(area.height.saturating_sub(2));
    let body_height = area.height - 2 - band_height;
    let body_rect = Rect {
        x: area.x,
        y: area.y + 1,
        width: area.width,
        height: body_height,
    };
    let band_rect = Rect {
        x: area.x,
        y: area.y + 1 + body_height,
        width: area.width,
        height: band_height,
    };

    let projects = view::build_projects(sessions, naming, now, activity);
    let header = compute_header_counts(&projects);
    let hidden = hidden_projects(&projects);
    let tick = (now.epoch_millis().max(0) / 250) as usize;
    // Fine wall-clock for the waiting-stripe scan animation — unlike `tick`
    // (quantized to 250ms for the running spinner), this advances every
    // frame so the stripe bounce is smooth when the loop redraws fast.
    let scan_ms = now.epoch_millis().max(0) as u64;

    // R9: zero sessions active within the current window.
    let any_active = projects
        .iter()
        .any(|p| p.sessions.iter().any(|s| s.state != State::Idle));
    if !any_active {
        let hidden_idle_count: usize = projects.iter().map(|p| p.sessions.len()).sum();
        draw_empty_state(f, body_rect, window_minutes, hidden_idle_count);
        if band_height > 0 {
            quota_band::draw(f, band_rect, quotas, now, quota_mode);
        }
        draw_header(f, header_rect, &header, health);
        draw_footer(f, footer_rect, window_label, &header, hidden.len());
        return DrawReport {
            too_small: false,
            empty_state: Some(EmptyStateReport {
                window_minutes,
                hidden_idle_count,
            }),
            header,
            hidden_projects: hidden,
            aggregate: None,
            regions: vec![],
        };
    }

    let body_layout = layout_cache.get_or_compute(&projects, body_rect);

    let mut region_reports = Vec::with_capacity(body_layout.regions.len());
    for rc in &body_layout.regions {
        region_reports.push(frame::draw_region(
            f, &projects, rc, tick, scan_ms, selected,
        ));
    }

    let aggregate_report = body_layout.aggregate.as_ref().map(|agg| {
        frame::draw_aggregate(f, agg);
        AggregateReport {
            raw: agg.raw,
            project_count: agg.project_indices.len(),
            session_count: agg.session_count,
        }
    });

    if band_height > 0 {
        quota_band::draw(f, band_rect, quotas, now, quota_mode);
    }
    draw_header(f, header_rect, &header, health);
    draw_footer(f, footer_rect, window_label, &header, hidden.len());

    DrawReport {
        too_small: false,
        empty_state: None,
        header,
        hidden_projects: hidden,
        aggregate: aggregate_report,
        regions: region_reports,
    }
}

/// `pub(crate)` (not module-private) so `json_stream::dto::build_snapshot`
/// can reuse this exact TUI aggregate-counting rule for `layout.counts`
/// (`tasks/2026-09-18-agentgrid-json-state-stream.requirements.md` R29 —
/// "same aggregate semantics as the TUI") rather than re-deriving it. Pure
/// visibility change; the function's own logic and this module's other
/// behavior are unchanged.
pub(crate) fn compute_header_counts(projects: &[ProjectView]) -> HeaderCounts {
    let mut hc = HeaderCounts::default();
    for project in projects {
        hc.projects += 1;
        for s in &project.sessions {
            hc.sessions += 1;
            match s.state {
                State::Question => hc.q += 1,
                // Permission is a needs-you sub-state (`snapshot::NeedsKind`
                // doc comment) — folded into the same aggregate counter as
                // plain NeedsYou; the per-tile look stays distinct
                // (`block.rs`'s `Bucket::Permission`).
                State::NeedsYou | State::Permission => hc.need += 1,
                State::Running => hc.run += 1,
                State::Unknown => hc.unknown += 1,
                // Stale is folded into the header's `idle` aggregate rather
                // than getting its own `HeaderCounts` field: from a "how
                // many sessions actually need me" bird's-eye count, a
                // lease-expired/unconfirmed session costs the same
                // attention as a genuinely idle one. It still renders its
                // own distinct tile (`block.rs`'s `Bucket::Stale`) — only
                // this aggregate header count leaves the two indistinguishable.
                State::Stale | State::Idle => hc.idle += 1,
            }
        }
    }
    hc
}

fn hidden_projects(projects: &[ProjectView]) -> Vec<(String, usize)> {
    projects
        .iter()
        .filter(|p| p.is_all_idle())
        .map(|p| (p.name.clone(), p.sessions.len()))
        .collect()
}

/// Design rule 4: ` ↪ sessions` in accent bold, `  N projects · M
/// sessions` dim, right-aligned `● K need you   ▶ R running` (the
/// need-you count is `Question` + `NeedsYou` + `Permission` combined — this
/// render path never distinguishes them, see `block.rs`'s `Bucket` doc
/// comment).
/// The running mark here is the static one, not the animated spinner — a
/// count, not "this one thing is running right now"
/// (`palette::running_glyph`'s doc comment).
fn draw_header(f: &mut Frame, rect: Rect, hc: &HeaderCounts, health: Option<&HealthSnapshot>) {
    if rect.width == 0 {
        return;
    }
    let left_line = Line::from(vec![
        Span::styled(
            " \u{21aa} sessions",
            Style::new()
                .fg(palette::ACCENT)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            format!("  {} projects \u{b7} {} sessions", hc.projects, hc.sessions),
            Style::new().fg(palette::TEXT_DIM),
        ),
    ]);
    f.buffer_mut()
        .set_line(rect.x, rect.y, &left_line, rect.width);
    let need = hc.q + hc.need;
    let need_text = format!("\u{25cf} {need} need you");
    let run_text = format!("{} {} running", palette::running_static_glyph(), hc.run);
    let gap = "   ";
    let count_len = need_text.chars().count() + gap.len() + run_text.chars().count();
    let health_parts = health.map(|snapshot| {
        let opencode = match snapshot.opencode_state {
            OpencodeState::SseLive => ("● opencode", palette::STATUS_RUNNING),
            OpencodeState::SseReconnecting => ("◐ opencode-degraded", palette::STATUS_NEEDS_YOU),
            OpencodeState::Unavailable => ("○ opencode-off", palette::TEXT_DIM),
        };
        let claude = match snapshot.claude_state {
            ClaudeState::Listening => ("● claude", palette::STATUS_RUNNING),
            ClaudeState::Unavailable => ("○ claude-off", palette::TEXT_DIM),
        };
        let omp = match snapshot.omp_state {
            OmpState::Listening => ("● omp", palette::STATUS_RUNNING),
            OmpState::Unavailable => ("○ omp-off", palette::TEXT_DIM),
        };
        (opencode, claude, omp)
    });
    let health_len = health_parts.map(|(opencode, claude, _omp)| {
        opencode.0.chars().count() + gap.len() + claude.0.chars().count()
    });
    let omp_len = health_parts.map(|(_, _, omp)| omp.0.chars().count());
    let show_health =
        health_len.is_some_and(|len| count_len + gap.len() + len < rect.width as usize);
    // The omp pair is admitted only once its own complete text plus the gap
    // separating it from the claude pair also fits, so narrowing can only
    // drop it whole — never leave a clipped `omp`/`omp-` tail behind.
    let show_omp = if show_health {
        let omp_len = omp_len.expect("show_health implies health parts");
        count_len + gap.len() + health_len.unwrap() + gap.len() + omp_len < rect.width as usize
    } else {
        false
    };
    let right_len = count_len
        + if show_health {
            gap.len() + health_len.unwrap()
        } else {
            0
        }
        + if show_omp {
            gap.len() + omp_len.unwrap()
        } else {
            0
        };
    if right_len < rect.width as usize {
        let x = rect.x + rect.width - right_len as u16 - 1;
        let mut spans = vec![
            Span::styled(
                need_text,
                Style::new()
                    .fg(palette::STATUS_NEEDS_YOU)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::raw(gap),
            Span::styled(
                run_text,
                Style::new()
                    .fg(palette::STATUS_RUNNING)
                    .add_modifier(Modifier::BOLD),
            ),
        ];
        if show_health {
            let (opencode, claude, omp) = health_parts.expect("show_health implies health parts");
            spans.extend([
                Span::raw(gap),
                Span::styled(
                    opencode.0,
                    Style::new().fg(opencode.1).add_modifier(Modifier::BOLD),
                ),
                Span::raw(gap),
                Span::styled(
                    claude.0,
                    Style::new().fg(claude.1).add_modifier(Modifier::BOLD),
                ),
            ]);
            if show_omp {
                spans.extend([
                    Span::raw(gap),
                    Span::styled(
                        omp.0,
                        Style::new().fg(omp.1).add_modifier(Modifier::BOLD),
                    ),
                ]);
            }
        }
        f.buffer_mut()
            .set_line(x, rect.y, &Line::from(spans), right_len as u16);
    }
}

const FOOTER_KEYS: [(&str, &str); 6] = [
    ("j/k", "move"),
    ("]", "window"),
    ("a", "all"),
    ("x", "close"),
    ("?", "help"),
    ("q", "quit"),
];

/// Design rule 5: the key bar with each key letter in accent and its word
/// in secondary text, then right-aligned window/live/idle/hidden state in
/// dim text.
fn draw_footer(
    f: &mut Frame,
    rect: Rect,
    window_label: &str,
    hc: &HeaderCounts,
    hidden_count: usize,
) {
    if rect.width == 0 {
        return;
    }
    let mut spans: Vec<Span<'static>> = vec![Span::raw(" ")];
    for (i, (key, word)) in FOOTER_KEYS.iter().enumerate() {
        if i > 0 {
            spans.push(Span::raw("   "));
        }
        spans.push(Span::styled(
            *key,
            Style::new()
                .fg(palette::ACCENT)
                .add_modifier(Modifier::BOLD),
        ));
        spans.push(Span::styled(
            format!(" {word}"),
            Style::new().fg(palette::TEXT_SECONDARY),
        ));
    }
    spans.push(Span::raw(" "));
    let left_line = Line::from(spans);
    f.buffer_mut()
        .set_line(rect.x, rect.y, &left_line, rect.width);

    let live = hc.sessions.saturating_sub(hc.idle);
    let mut right_text = format!(
        "window {window_label} \u{b7} {live} live \u{b7} {} idle",
        hc.idle
    );
    if hidden_count > 0 {
        let noun = if hidden_count == 1 {
            "project"
        } else {
            "projects"
        };
        right_text.push_str(&format!(" \u{b7} {hidden_count} {noun} hidden"));
    }
    let right_len = right_text.chars().count() as u16;
    if right_len < rect.width {
        let x = rect.x + rect.width - right_len - 1;
        f.buffer_mut()
            .set_string(x, rect.y, &right_text, Style::new().fg(palette::TEXT_DIM));
    }
}

/// R9.1's panel.
fn draw_too_small(f: &mut Frame, area: Rect) {
    let msg = "terminal too small";
    if area.height == 0 {
        return;
    }
    let msg_w = (msg.chars().count() as u16).min(area.width);
    let x = area.x + area.width.saturating_sub(msg_w) / 2;
    let y = area.y + area.height / 2;
    f.buffer_mut()
        .set_string(x, y, msg, Style::new().fg(palette::TEXT_PRIMARY));
}

/// R9's panel.
fn draw_empty_state(f: &mut Frame, area: Rect, window_minutes: u32, hidden_idle_count: usize) {
    if area.height == 0 {
        return;
    }
    let msg = format!(
        "No sessions updated in last {window_minutes}m — {hidden_idle_count} older sessions hidden — press ] or a"
    );
    let msg_w = (msg.chars().count() as u16).min(area.width);
    let truncated = truncate_ellipsis(&msg, msg_w as usize);
    let x = area.x + area.width.saturating_sub(msg_w) / 2;
    let y = area.y + area.height / 2;
    f.buffer_mut()
        .set_string(x, y, &truncated, Style::new().fg(palette::TEXT_PRIMARY));
}

#[cfg(test)]
#[path = "mod_tests.rs"]
mod tests;
