//! The comparable core — [`SnapshotCore`] and the types it's built from,
//! structurally incapable of holding any field sampled or derived at
//! emission time (R37/R39): no `sequence`, `emitted_at`, `*_age_secs`, or
//! the `frame_at`/`sweep_at`/`envelope_at` triple (themselves recomputed
//! from a live `Instant` read on every call, despite looking like stored
//! timestamps — see `dto::OpencodeHealthDto`'s own doc comment). M2's
//! change-detection engine (T04) compares two `SnapshotCore` values with
//! `==`; this module is the compile-time guarantee that comparison can
//! never see a volatile field, because there is no field to see it in.
//!
//! CONTRACT: json_stream::comparable (requirements R37, R39, R41)
//!
//! GUARANTEES:
//!   - [`SnapshotCore`] and every type it is built from derive `PartialEq`,
//!     and `Eq` wherever every field supports it.
//!   - [`build_snapshot_core`] is the single mapping pass (R41): it is the
//!     only place `shell::reclassify::reclassify`, `mosaic::view::
//!     build_projects`, and `mosaic::compute_header_counts` are called for
//!     a given input. `dto::build_snapshot` composes the wire
//!     `SnapshotRecord` from this function's output plus the volatile
//!     fields it samples at its own call site — it never re-derives
//!     classification or layout.
//!
//! EXPECTS:
//!   - Same caller contract as `dto::build_snapshot` (see that function's
//!     doc comment): `sessions` not yet reclassified, `naming` already
//!     claimed every session in `sessions`.

use std::collections::HashMap;

use crate::health::HealthSnapshot;
use crate::mosaic::compute_header_counts;
use crate::mosaic::view::{self, ProjectView, SessionView, SubagentView};
use crate::naming::NamingClaimMap;
use crate::shell::reclassify::reclassify;
use crate::shell::window::Window;
use crate::snapshot::{SessionSnapshot, Timestamp};

use super::dto::{
    self, ClassificationDto, ClaudeStateDto, CountsDto, InventoryProjectDto, LayoutDto,
    LayoutProjectDto, LayoutSessionDto, LayoutSubagentDto, OpencodeStateDto, SessionState,
    WindowDto, SCHEMA_VERSION,
};

/// R20/R21's session inventory entry, minus the one volatile field
/// (`last_activity_age_secs`) `dto::InventorySessionDto` carries.
/// `last_activity_at`/`created_at` stay as [`Timestamp`] here — real stored
/// facts (`SessionSnapshot::last_updated`/`created_at`), not sampled at
/// emission time — `dto`'s decoration step converts them to epoch millis
/// for the wire.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct InventorySessionCore {
    pub(crate) id: String,
    pub(crate) source: String,
    pub(crate) project_id: String,
    pub(crate) parent_id: Option<String>,
    pub(crate) name: String,
    pub(crate) last_activity_at: Timestamp,
    pub(crate) created_at: Timestamp,
    pub(crate) current_action: Option<String>,
    pub(crate) wire_title: Option<String>,
    pub(crate) model: Option<String>,
    pub(crate) recent_actions: Vec<String>,
    pub(crate) classification: ClassificationDto,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct InventoryCore {
    pub(crate) projects: Vec<InventoryProjectDto>,
    pub(crate) sessions: Vec<InventorySessionCore>,
    pub(crate) counts: CountsDto,
}

/// R30's OpenCode health facet, minus the `frame_age_secs`/`frame_at`/
/// `sweep_age_secs`/`sweep_at` volatile quartet `dto::OpencodeHealthDto`
/// carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct OpencodeHealthCore {
    pub(crate) state: OpencodeStateDto,
}

/// R30's Claude health facet, minus the `envelope_age_secs`/`envelope_at`
/// volatile pair `dto::ClaudeHealthDto` carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ClaudeHealthCore {
    pub(crate) state: ClaudeStateDto,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct HealthCore {
    pub(crate) opencode: OpencodeHealthCore,
    pub(crate) claude: ClaudeHealthCore,
}

/// The comparable core of one `snapshot` record (R17), minus `sequence`
/// and `emitted_at` — the two volatile fields on `dto::SnapshotRecord`
/// itself. `layout` reuses `dto::LayoutDto` unmodified: none of
/// `LayoutProjectDto`/`LayoutSessionDto`/`LayoutSubagentDto`'s fields are
/// on the volatile list, so there is no separate layout-core type to
/// maintain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SnapshotCore {
    pub(crate) schema_version: u32,
    pub(crate) record_type: &'static str,
    pub(crate) agentgrid_version: String,
    pub(crate) window: WindowDto,
    pub(crate) inventory: InventoryCore,
    pub(crate) layout: LayoutDto,
    pub(crate) health: HealthCore,
}

/// Builds the comparable core from `sessions` (not yet reclassified —
/// this function runs `reclassify` itself, exactly once), `naming`
/// (already expected to have claimed every session in `sessions`), the
/// active `window`, an already-derived `health`, the render-time clock
/// `now`, and the running `agentgrid_version` string. `now` is consumed
/// only to drive classification (`reclassify`, `view::build_projects`) —
/// never stored, so nothing here can become a sampled-at-emission-time
/// field.
pub(crate) fn build_snapshot_core(
    sessions: Vec<SessionSnapshot>,
    naming: &NamingClaimMap,
    window: Window,
    health: &HealthSnapshot,
    now: Timestamp,
    agentgrid_version: &str,
) -> SnapshotCore {
    let reclassified = reclassify(sessions, now, window);

    let inventory_sessions: Vec<InventorySessionCore> = reclassified
        .iter()
        .map(|s| inventory_session_core(s, naming))
        .collect();

    // `build_projects` needs an activity map (`mosaic::ACTIVITY_BUCKETS`
    // sparkline data) it never uses here — this DTO carries no sparkline
    // field (out of the R21/R31 field list), so an empty map is correct,
    // not a stand-in for missing data (mirrors `examples/mosaic_dump.rs`'s
    // own empty-map fixture use).
    let activity = HashMap::new();
    let projects = view::build_projects(&reclassified, naming, now, &activity);

    let inventory_projects: Vec<InventoryProjectDto> = projects
        .iter()
        .map(|p| InventoryProjectDto {
            id: dto::project_identity(&p.project_id),
            name: p.name.clone(),
        })
        .collect();

    let inventory_counts = dto::fold_counts(
        inventory_sessions.iter().map(|s| s.classification.state),
        inventory_projects.len(),
    );

    // Calls the TUI's own header-aggregate function directly (R29 — "same
    // aggregate semantics as the TUI"), rather than re-deriving the fold:
    // `layout.counts` and the TUI header consume the exact same `&[
    // ProjectView]` shape, so there's no reason to duplicate the rule here.
    let layout_counts = CountsDto::from(compute_header_counts(&projects));

    let layout_projects: Vec<LayoutProjectDto> = projects
        .iter()
        .filter(|p| !p.is_all_idle())
        .map(layout_project)
        .collect();

    SnapshotCore {
        schema_version: SCHEMA_VERSION,
        record_type: "snapshot",
        agentgrid_version: agentgrid_version.to_string(),
        window: WindowDto::from_window(window),
        inventory: InventoryCore {
            projects: inventory_projects,
            sessions: inventory_sessions,
            counts: inventory_counts,
        },
        layout: LayoutDto {
            projects: layout_projects,
            counts: layout_counts,
        },
        health: HealthCore {
            opencode: OpencodeHealthCore {
                state: health.opencode_state.into(),
            },
            claude: ClaudeHealthCore {
                state: health.claude_state.into(),
            },
        },
    }
}

fn inventory_session_core(
    snapshot: &SessionSnapshot,
    naming: &NamingClaimMap,
) -> InventorySessionCore {
    let (state, needs_kind) = dto::from_observation(snapshot.observation, &snapshot.attention);
    InventorySessionCore {
        id: dto::session_identity(&snapshot.session_id),
        source: snapshot.session_id.harness.0.to_string(),
        project_id: dto::project_identity(&snapshot.project_id),
        parent_id: snapshot.parent_id.as_ref().map(dto::session_identity),
        name: dto::display_name(naming, &snapshot.session_id),
        last_activity_at: snapshot.last_updated,
        created_at: snapshot.created_at,
        current_action: snapshot.current_action.clone(),
        wire_title: snapshot.wire_title.clone(),
        model: snapshot.model.clone(),
        recent_actions: snapshot.recent_actions.clone(),
        classification: ClassificationDto {
            state,
            needs_kind,
            visible: state != SessionState::Idle,
        },
    }
}

fn layout_project(p: &ProjectView) -> LayoutProjectDto {
    LayoutProjectDto {
        id: dto::project_identity(&p.project_id),
        name: p.name.clone(),
        sessions: p
            .sessions
            .iter()
            .filter(|s| dto::from_view_state(s.state).0 != SessionState::Idle)
            .map(layout_session)
            .collect(),
    }
}

fn layout_session(s: &SessionView) -> LayoutSessionDto {
    let (state, needs_kind) = dto::from_view_state(s.state);
    LayoutSessionDto {
        id: dto::session_identity(&s.session_id),
        name: s.nick.clone(),
        state,
        needs_kind,
        current_action: s.action.clone(),
        subagents: s.subs.iter().map(layout_subagent).collect(),
    }
}

fn layout_subagent(s: &SubagentView) -> LayoutSubagentDto {
    let (state, needs_kind) = dto::from_view_state(s.state);
    LayoutSubagentDto {
        name: s.nick.clone(),
        action: s.action.clone(),
        state,
        needs_kind,
    }
}
