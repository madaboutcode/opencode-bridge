//! Geometry only: project regions (one squarify call, real cell units) and,
//! inside each drawn region, active-session tiles (a second squarify call)
//! plus the idle chip row. No drawing, no text — see `frame.rs` /
//! `block.rs` for that. `layout.md` R5-R5.11. (Superseded 2026-09-06: the
//! project-region pass used to run squarify in a height-doubled virtual
//! space to correct for the terminal's ~2:1 character aspect —
//! `pack_by_weight`'s doc comment explains why that's gone; `squarify.rs`'s
//! own `TARGET_ASPECT` is the only place that correction lives now.)
//!
//! Ported from the verified spike
//! (`tmp/20260901-prototype-dashboard-layout/src/layout.rs`) and adapted to
//! read `crate::mosaic::view::{ProjectView, SessionView}` instead of the
//! spike's fixture types. Two behaviors the spike didn't implement are
//! added here, per the T11 contract's instruction to "fill in whatever the
//! spike doesn't already cover" against R9/R5.5/R5.6's exact wording:
//!
//! 1. **R5.5's 14x7 region-minimum threshold.** The spike's own
//!    `RegionKind` split only ever checked `plate.height == 1` (a 1-row
//!    sliver) — it never checked the spec's actual 14x7 number, so a
//!    region sized e.g. 14x6 would still get full tiles, not a
//!    project-summary tile. `RegionKind::Summary` below is gated on the
//!    real threshold.
//! 2. **R5.6's 3-tile-per-project cap and overflow chip.** The spike's
//!    `build_region_content` fed every active session into squarify with
//!    no cap at all. `MAX_TILES_PER_PROJECT` below caps it and folds the
//!    rest into the same bottom-row mechanism the spike already had for
//!    idle chips (see `RegionContent::bottom_row_rect`'s doc comment for
//!    why sharing that mechanism, rather than inventing new geometry, was
//!    the chosen design).
//!
//! A third gap — R9.2's "aggregated `+N projects` chip" degrade step for
//! when even project-summary tiles don't all fit — is also new here (the
//! spike had no third degrade step at all: an undersized region just
//! silently vanished). See [`layout_body`]'s doc comment.

use ratatui::layout::Rect;

use crate::mosaic::squarify::{self, TreemapItem};
use crate::mosaic::view::{ProjectView, SessionView, State};
use crate::snapshot::SessionId;

/// `layout.md` R5.5.
pub const TILE_MIN_W: u16 = 12;
pub const TILE_MIN_H: u16 = 5;
pub const REGION_MIN_W: u16 = 14;
pub const REGION_MIN_H: u16 = 7;
pub const VIEWPORT_MIN_W: u16 = 40;
pub const VIEWPORT_MIN_H: u16 = 12;

/// The floor below which even a project-summary tag can't render at all —
/// where R9.2's third degrade step (the aggregated `+N projects` chip)
/// takes over from the second (project-summary tile). Measured on the
/// *raw* (pre-inset) allocation, matching the "don't draw a sliver" floor
/// the spike already used for its own not-drawn check (`plate.width < 6`,
/// i.e. `raw.width < 7` once the 1-cell inset is accounted for) — this
/// port routes what the spike silently dropped at that floor into the
/// aggregate chip instead of vanishing it.
const SUMMARY_FLOOR_W: u16 = 7;
const SUMMARY_FLOOR_H: u16 = 2;

/// `layout.md` R5.6.
const MAX_TILES_PER_PROJECT: usize = 3;

/// `layout.md` R5.1/R5.2's per-session base weight — urgency-based, not a
/// flat count. Used both as a project's total region weight (summed over
/// only its in-window sessions, R5.1) and as a session's own tile weight
/// within its region (R5.2) — the same number either way; a session's
/// subagent count is never added (R5.2, superseded 2026-09-04). Idle
/// (out-of-window) sessions carry no entry here at all: they contribute
/// zero weight and are never tiled (R5.2, R5.5's "no exemption" rule).
/// Named constants, not inlined, so retuning the ratio later doesn't mean
/// hunting for magic numbers.
pub const WEIGHT_NEEDS_YOU: f64 = 2.0;
pub const WEIGHT_RUNNING: f64 = 3.0;
/// `State::Stale`'s tile weight (`tasks/2026-09-10-liveness-lease/PLAN.md`
/// follow-up) — below both, since a lease-expired badge is no longer
/// confirmed to be doing the growing, ever-changing work `WEIGHT_RUNNING`'s
/// own doc comment gives extra room for; still above zero, unlike `Idle`,
/// since a Stale session stays tiled and needs a legible tile, not a sliver.
pub const WEIGHT_STALE: f64 = 1.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RegionKind {
    /// Below R5.5's 14x7 region minimum: name + status counts only, no
    /// individual session tiles (R9.2's second degrade step).
    Summary,
    /// Full tag row + session tiles + idle/overflow row.
    Full,
}

#[derive(Clone, Debug)]
pub struct RegionLayout {
    pub project_idx: usize,
    /// pre-inset allocated rect, straight from squarify + edge snap.
    pub raw: Rect,
    /// post-inset drawn rect (1 col right / 1 row bottom gutter).
    pub plate: Rect,
    pub weight: f64,
    pub kind: RegionKind,
}

impl RegionLayout {
    /// max(w, 2h) / min(w, 2h), using the raw (pre-inset) allocation — the
    /// number evidence reports track, since it measures what squarify
    /// actually gave the project, not the cosmetic gutter trim.
    pub fn aspect_ratio(&self) -> f64 {
        let w = self.raw.width as f64;
        let h = (self.raw.height as f64) * 2.0;
        if w <= 0.0 || h <= 0.0 {
            return f64::INFINITY;
        }
        w.max(h) / w.min(h)
    }
}

#[derive(Clone, Debug)]
pub struct TileLayout {
    pub session_idx: usize,
    pub raw: Rect,
    /// post-inset content rect (1 col right / 1 row bottom). Zero-sized if degenerate.
    pub plate: Rect,
    pub weight: f64,
}

#[derive(Clone, Debug)]
pub struct RegionContent {
    pub region: RegionLayout,
    pub tag_rect: Rect,
    /// The region's bottom row, shared by two R5.2/R5.6 concerns: idle
    /// chips (`○ nick · age`) and, when this project had more than
    /// [`MAX_TILES_PER_PROJECT`] active sessions, the R5.6 overflow chip
    /// (`+N sessions`) appended after them. The spec gives the idle row an
    /// exact height-threshold rule (R5.2: `h>=3` shows it, `h==2` folds
    /// into the tag row, `h==1` tag-row-only) but says nothing about a
    /// *separate* geometry for the overflow chip beyond "a small,
    /// unweighted... chip" — reusing the idle row's already-specified
    /// slot, rather than inventing new geometry the spec doesn't
    /// describe, is this port's chosen reading (flagged in the T11 report
    /// as a within-spec judgment call, not a literal rule).
    pub bottom_row_rect: Option<Rect>,
    pub tiles: Vec<TileLayout>,
    /// Count of this project's out-of-window ("idle") sessions, whether or
    /// not the bottom row is drawn. `layout.md` R5.2 (as revised): idle
    /// sessions are no longer rendered as individual named chips — only
    /// this bare count feeds the bottom row's `+N idle` text, reusing
    /// R5.6's existing overflow-chip mechanic rather than per-session
    /// geometry.
    pub idle_count: usize,
    /// Active sessions beyond the R5.6 cap, in the same priority order
    /// they were dropped from — render turns this into the `+N sessions`
    /// chip text.
    pub overflow_count: usize,
}

/// R9.2's third degrade step: a project whose squarify allocation came out
/// below even the project-summary floor gets folded into this single
/// aggregate chip instead of drawing an unreadable sliver or silently
/// vanishing (the spike's own gap — see this module's doc comment).
#[derive(Clone, Debug)]
pub struct AggregateChip {
    pub raw: Rect,
    pub plate: Rect,
    pub project_indices: Vec<usize>,
    pub session_count: usize,
}

#[derive(Clone, Debug, Default)]
pub struct BodyLayout {
    pub regions: Vec<RegionContent>,
    pub aggregate: Option<AggregateChip>,
}

/// Thin wrapper over `squarify::squarify` that packs `(idx, weight)` pairs
/// into `area` and translates squarify's positional result indices back to
/// the caller's own `idx`.
///
/// **Superseded 2026-09-06:** this function used to run squarify in a
/// height-doubled *virtual* space and halve the result back — a second,
/// independent correction for the terminal's ~2:1 character aspect, on top
/// of whatever `squarify.rs` itself did. That duplication is exactly what
/// broke: `squarify.rs` now has its own `TARGET_ASPECT = 4.0` (cells) built
/// in, so the two corrections were compounding — a region needed real
/// width > 8x real height (4.0 x this function's own 2x) before it would
/// ever split side by side, which real terminal regions essentially never
/// clear. `TARGET_ASPECT` in `squarify.rs` is now the *only* place the
/// terminal's cell shape is encoded; this function runs on `area`
/// unmodified, in real cell units, with no virtual space and no rounding
/// step to undo.
fn pack_by_weight(items: &[(usize, f64)], area: Rect) -> Vec<(usize, Rect)> {
    if items.is_empty() || area.width == 0 || area.height == 0 {
        return vec![];
    }
    let treemap_items: Vec<TreemapItem> = items
        .iter()
        .map(|(idx, w)| TreemapItem {
            id: idx.to_string(),
            weight: *w,
        })
        .collect();
    squarify::squarify(&treemap_items, area)
        .into_iter()
        .map(|(item_i, r)| (items[item_i].0, r))
        .collect()
}

/// Sort key for tiling: question/permission (tied — see below) -> needs-you
/// (longest wait first) -> running -> idle.
fn session_order_key(s: &SessionView) -> (u8, i64) {
    match s.state {
        // `Permission` shares Question's tier: both were the same
        // `question: true` state before `NeedsKind` split them, so tying
        // them here preserves prior ordering exactly — the scoping gate
        // kept the tie (no new prioritization for permission; `layout.md`
        // R5.6 documents it).
        State::Question | State::Permission => (0, -(s.wait_m.unwrap_or(0) as i64)),
        State::NeedsYou => (1, -(s.wait_m.unwrap_or(0) as i64)),
        State::Running => (2, 0),
        State::Unknown => (3, 0),
        // Stale sorts after Running (it's a lease-expired, unconfirmed
        // badge, not a healthy in-progress one) but stays ahead of Idle,
        // since it's still a tiled/active session the user may want to
        // notice and check on.
        State::Stale => (4, 0),
        State::Idle => (5, 0),
    }
}

/// Content-demand weight (`visuals.md` R6.1: status is colour/glyph/order,
/// never geometry) — urgency-based per `layout.md` R5.2: `needs-you` (either
/// sub-state, question badge or plain) and `running` use the named base
/// constants above; `idle` never reaches this function (idle sessions are
/// filtered out before tile packing, and excluded from region weight by
/// `project_weight` below) but is given an explicit `0.0` rather than an
/// unreachable panic, matching R5.2's "idle sessions carry no weight" rule
/// literally rather than relying on every caller to filter first.
///
/// A session's subagent count does NOT add weight (R5.2, superseded
/// 2026-09-04): whether a session has 0 or 5 subagents working under it,
/// its tile is sized the same as any other session in the same state. A
/// subagent is content inside the tile (`ladder.rs`), never a geometry
/// input — otherwise two equally-urgent sessions get different widths for
/// a reason the user has no way to see from the region boundary alone.
///
/// **Superseded 2026-09-06:** `running` (3) now outweighs `needs-you` (2) —
/// the reverse of the original table. Colour, glyph, and sort order are
/// still what tells the user *where to go* (a `needs-you` tile is still
/// picked out by colour and sorted first, R5.6), but tile *area* is about
/// what the user is *watching*: a running session's content — current
/// action, subagent lines, recent-actions history, the activity
/// sparkline — keeps growing turn by turn, while a waiting session's tile
/// (the question text, the wire title, the last user prompt) is already
/// fully written and doesn't change until someone replies. Giving the
/// still-growing tile more room to show that growth, not the static one,
/// is the reasoning; the mechanism (weight feeds `layout.md` R5.1/R5.2's
/// squarify pass) is unchanged.
fn tile_weight(s: &SessionView) -> f64 {
    match s.state {
        State::Question | State::NeedsYou | State::Permission => WEIGHT_NEEDS_YOU,
        State::Running => WEIGHT_RUNNING,
        State::Unknown | State::Stale => WEIGHT_STALE,
        State::Idle => 0.0,
    }
}

/// `layout.md` R5.1: a project's total region weight is the sum of its
/// in-window sessions' own per-session weight (point 3/R5.2's table) —
/// out-of-window ("idle") sessions contribute nothing, so a project with
/// only idle sessions sums to exactly zero (matching `is_all_idle`'s
/// region-exclusion check below).
fn project_weight(p: &ProjectView) -> f64 {
    p.sessions
        .iter()
        .filter(|s| s.state != State::Idle)
        .map(tile_weight)
        .sum()
}

fn inset(r: Rect) -> Rect {
    Rect {
        x: r.x,
        y: r.y,
        width: r.width.saturating_sub(1),
        height: r.height.saturating_sub(1),
    }
}

/// Lays out every project region — and, per R9.2, the aggregate chip for
/// any that don't fit even as a summary — plus tiles/idle row within each
/// `Full`-kind region. `body` is the area below the header and above the
/// footer.
pub fn layout_body(projects: &[ProjectView], body: Rect) -> BodyLayout {
    let region_items: Vec<(usize, f64)> = projects
        .iter()
        .enumerate()
        .filter(|(_, p)| !p.is_all_idle())
        .map(|(idx, p)| (idx, project_weight(p)))
        .collect();

    if region_items.is_empty() {
        return BodyLayout::default();
    }

    let weight_of = |idx: usize| -> f64 {
        region_items
            .iter()
            .find(|(i, _)| *i == idx)
            .map(|(_, w)| *w)
            .unwrap_or(0.0)
    };

    let mut raw_regions = pack_by_weight(&region_items, body);
    raw_regions.sort_by_key(|(idx, _)| *idx);

    let (fits, undersized): (Vec<_>, Vec<_>) = raw_regions
        .into_iter()
        .partition(|(_, r)| r.width >= SUMMARY_FLOOR_W && r.height >= SUMMARY_FLOOR_H);

    if undersized.is_empty() {
        let regions = fits
            .into_iter()
            .map(|(idx, raw)| build_region(projects, idx, raw, weight_of(idx)))
            .collect();
        return BodyLayout {
            regions,
            aggregate: None,
        };
    }

    // R9.2 third degrade step: re-run squarify with the projects that DID
    // fit at their own weight, plus one synthetic aggregate item whose
    // weight is the summed weight of the projects that didn't — so the
    // aggregate chip gets a proportional slice instead of either stealing
    // space from projects that fit or being computed from a stale first
    // pass. Bounded to one re-pass (not recursive): at this scale
    // (`overview.md` R5.8, design center ~4 projects) this path is a
    // stress-only edge case, and a single re-pass already satisfies
    // R9.2's priority order (readability, then project presence, then
    // proportionality, then filling the screen) — iterating further would
    // be tuning a path the delivery profile explicitly treats as
    // secondary, not the design point.
    const AGGREGATE_MARKER: usize = usize::MAX;
    let agg_weight: f64 = undersized.iter().map(|(idx, _)| weight_of(*idx)).sum();
    let mut items2: Vec<(usize, f64)> = fits
        .iter()
        .map(|(idx, _)| (*idx, weight_of(*idx)))
        .collect();
    items2.push((AGGREGATE_MARKER, agg_weight));

    let raw2 = pack_by_weight(&items2, body);
    let mut regions = Vec::new();
    let mut aggregate = None;
    for (idx, raw) in raw2 {
        if idx == AGGREGATE_MARKER {
            let plate = inset(raw);
            let project_indices: Vec<usize> = undersized.iter().map(|(i, _)| *i).collect();
            let session_count: usize = project_indices
                .iter()
                .map(|&i| projects[i].sessions.len())
                .sum();
            aggregate = Some(AggregateChip {
                raw,
                plate,
                project_indices,
                session_count,
            });
        } else {
            regions.push(build_region(projects, idx, raw, weight_of(idx)));
        }
    }
    regions.sort_by_key(|r| r.region.project_idx);
    BodyLayout { regions, aggregate }
}

fn build_region(
    projects: &[ProjectView],
    project_idx: usize,
    raw: Rect,
    weight: f64,
) -> RegionContent {
    let plate = inset(raw);
    // R5.5: "a project region needs at least 14x7 cells" — read as the
    // outer/raw allocation, paralleling how the same rule phrases the tile
    // minimum ("12x5 cells outer, 10x3 usable after inset").
    let kind = if raw.width < REGION_MIN_W || raw.height < REGION_MIN_H {
        RegionKind::Summary
    } else {
        RegionKind::Full
    };
    let region = RegionLayout {
        project_idx,
        raw,
        plate,
        weight,
        kind,
    };

    let tag_rect = Rect {
        x: plate.x,
        y: plate.y,
        width: plate.width,
        height: 1,
    };

    let project = &projects[project_idx];
    // `layout.md` R5.2 (as revised): out-of-window sessions no longer get
    // individual chips — only a bare count feeds the bottom row's `+N idle`
    // text (point 5), reusing R5.6's overflow-chip mechanic.
    let idle_count = project
        .sessions
        .iter()
        .filter(|s| s.state == State::Idle)
        .count();

    if kind == RegionKind::Summary {
        return RegionContent {
            region,
            tag_rect,
            bottom_row_rect: None,
            tiles: vec![],
            idle_count,
            overflow_count: 0,
        };
    }

    let mut active: Vec<(usize, &SessionView)> = project
        .sessions
        .iter()
        .enumerate()
        .filter(|(_, s)| s.state != State::Idle)
        .collect();
    active.sort_by_key(|(_, s)| session_order_key(s));

    // R5.6: at most 3 tiles per project; the rest collapse into the
    // overflow chip instead of being tiled.
    let overflow_count = active.len().saturating_sub(MAX_TILES_PER_PROJECT);
    active.truncate(MAX_TILES_PER_PROJECT);

    let ph = plate.height;
    let bottom_row_needed = ph >= 3 && (idle_count > 0 || overflow_count > 0);
    let tile_rows = if bottom_row_needed { ph - 2 } else { ph - 1 };

    let bottom_row_rect = if bottom_row_needed {
        Some(Rect {
            x: plate.x,
            y: plate.y + ph - 1,
            width: plate.width,
            height: 1,
        })
    } else {
        None
    };
    let tile_area = Rect {
        x: plate.x,
        y: plate.y + 1,
        width: plate.width,
        height: tile_rows,
    };

    let tile_items: Vec<(usize, f64)> = active.iter().map(|(i, s)| (*i, tile_weight(s))).collect();
    let raw_tiles = pack_by_weight(&tile_items, tile_area);

    let weight_of = |idx: usize| -> f64 {
        tile_items
            .iter()
            .find(|(i, _)| *i == idx)
            .map(|(_, w)| *w)
            .unwrap_or(0.0)
    };

    let mut tiles: Vec<TileLayout> = raw_tiles
        .into_iter()
        .map(|(session_idx, raw)| TileLayout {
            session_idx,
            raw,
            plate: inset(raw),
            weight: weight_of(session_idx),
        })
        .collect();
    tiles.sort_by_key(|t| t.session_idx);

    RegionContent {
        region,
        tag_rect,
        bottom_row_rect,
        tiles,
        idle_count,
        overflow_count,
    }
}

/// One top-level session's coarse bucket for [`LayoutCache`]'s reflow gate
/// (`layout.md` R5.4, as revised): whether it's mid-turn, waiting on the
/// user, or outside the active window. `Question`, `Permission`, and
/// `NeedsYou` collapse to the same bucket deliberately — the question/
/// permission sub-badges are not one of the two named triggers, only the
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ReflowBucket {
    Running,
    Unknown,
    /// A lease expiring into `State::Stale` changes this session's own
    /// `tile_weight`/`session_order_key` (both give it a distinct tier from
    /// `Running`), so it must be its own reflow bucket too — collapsing it
    /// into `Running` would leave a stale layout's old weight/position
    /// cached past the transition, with nothing else to trigger a recompute.
    Stale,
    NeedsYou,
    Idle,
}

fn reflow_bucket(state: State) -> ReflowBucket {
    match state {
        State::Running => ReflowBucket::Running,
        State::Unknown => ReflowBucket::Unknown,
        State::Stale => ReflowBucket::Stale,
        State::Question | State::NeedsYou | State::Permission => ReflowBucket::NeedsYou,
        State::Idle => ReflowBucket::Idle,
    }
}

/// Ordered, not a set: `layout_body`'s output indexes into the exact
/// `projects` slice/order it was called with (`project_idx`/`session_idx`),
/// so reusing a cached [`BodyLayout`] is only safe when this exact ordered
/// sequence matches what produced it. An unordered comparison could miss a
/// reorder that isn't one of the two named triggers (e.g. the underlying
/// session map's iteration order shifting for an unrelated reason) and hand
/// back geometry that now points at the wrong session.
fn reflow_signature(projects: &[ProjectView]) -> Vec<(SessionId, ReflowBucket)> {
    projects
        .iter()
        .flat_map(|p| {
            p.sessions
                .iter()
                .map(|s| (s.session_id.clone(), reflow_bucket(s.state)))
        })
        .collect()
}

struct CachedLayout {
    signature: Vec<(SessionId, ReflowBucket)>,
    body_rect: Rect,
    body_layout: BodyLayout,
}

/// `layout.md` R5.4 (as revised, point 6): recompute the squarify geometry
/// only when a session crosses into/out of the active window, or switches
/// between `running` and `needs-you` — or the viewport resizes — not on
/// every redraw. Tile *content* (elapsed time, current action, subagent
/// text) still redraws fresh every frame regardless, since `render::draw`
/// rebuilds `ProjectView`/`SessionView` from live data on every call; only
/// the Rects this cache hands back can go a frame or more without a fresh
/// `squarify` pass. Owned by `shell::app::App` across frames — every other
/// caller (tests, the `mosaic_dump` example) passes a fresh, empty cache,
/// which is exactly equivalent to the old always-recompute behavior.
#[derive(Default)]
pub struct LayoutCache {
    entry: Option<CachedLayout>,
}

impl LayoutCache {
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the cached `BodyLayout` if the reflow signature and viewport
    /// are unchanged since the last call, otherwise runs `layout_body` and
    /// caches the fresh result for next time.
    pub(crate) fn get_or_compute(&mut self, projects: &[ProjectView], body: Rect) -> BodyLayout {
        let signature = reflow_signature(projects);
        if let Some(cached) = &self.entry {
            if cached.signature == signature && cached.body_rect == body {
                return cached.body_layout.clone();
            }
        }
        let fresh = layout_body(projects, body);
        self.entry = Some(CachedLayout {
            signature,
            body_rect: body,
            body_layout: fresh.clone(),
        });
        fresh
    }
}

#[cfg(test)]
#[path = "layout_tests.rs"]
mod tests;
