//! Render-evidence types — what a `draw()` call actually put on screen,
//! independent of how it drew it. `shell::nav::reading_order` and
//! `shell/app.rs`'s selection stepping consume `DrawReport::regions`/
//! `tiles` directly; `examples/mosaic_dump.rs` prints these fields as its
//! proof-of-render evidence.
//!
//! Split out of the old `render.rs` (the v1 draw path, retired) rather
//! than folded into `mod.rs`/`frame.rs`/`block.rs`: these structs are pure
//! data, shared by the geometry (`layout.rs`) and drawing (`frame.rs`/
//! `block.rs`) modules without either owning them.

use ratatui::layout::Rect;

use crate::mosaic::layout::RegionKind;
use crate::snapshot::SessionId;

pub struct TileReport {
    /// The tiled session's stable identity — lets the shell map a selected
    /// tile (a `nav::TileId` of project-index + nickname, which is only
    /// unique per project) back to the one session it stands for, e.g. to
    /// dismiss it (`interactions.md` R7.2).
    pub session_id: SessionId,
    pub session_nick: String,
    pub raw: Rect,
    pub weight: f64,
    pub wi: u16,
    pub h: u16,
    pub regime: &'static str,
    pub blocks_rendered: Vec<&'static str>,
    pub blank_rows_left: usize,
    pub dropped: bool,
}

pub struct BottomRowReport {
    pub idle_overflow_count: usize,
    pub session_overflow_count: usize,
}

pub struct RegionReport {
    pub project_name: String,
    pub project_idx: usize,
    pub raw: Rect,
    pub plate: Rect,
    pub kind: RegionKind,
    pub weight: f64,
    pub aspect: f64,
    pub tag_counts_shown: bool,
    pub bottom_row: Option<BottomRowReport>,
    pub tiles: Vec<TileReport>,
}

pub struct AggregateReport {
    pub raw: Rect,
    pub project_count: usize,
    pub session_count: usize,
}

pub struct EmptyStateReport {
    pub window_minutes: u32,
    pub hidden_idle_count: usize,
}

#[derive(Default)]
pub struct HeaderCounts {
    pub projects: usize,
    pub sessions: usize,
    pub q: usize,
    pub need: usize,
    pub run: usize,
    pub idle: usize,
    pub unknown: usize,
}

pub struct DrawReport {
    pub too_small: bool,
    pub empty_state: Option<EmptyStateReport>,
    pub header: HeaderCounts,
    pub hidden_projects: Vec<(String, usize)>,
    pub aggregate: Option<AggregateReport>,
    pub regions: Vec<RegionReport>,
}
