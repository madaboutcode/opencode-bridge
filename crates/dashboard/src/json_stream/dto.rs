//! The public JSON wire types for `agentgrid --json` (requirements R6,
//! R13-R15, R17-R31, R40) and [`build_snapshot`], the pure mapping function
//! that builds them from this crate's existing classified state.
//!
//! Every type here is a dedicated DTO (R40): none derives from, wraps, or
//! re-exports `SessionSnapshot`, `AttentionState`, `LivenessBasis`, or any
//! other internal type. Every type derives `Serialize` only, never
//! `Deserialize` (R14 governs what a *consumer* does with unknown fields;
//! this crate never parses its own wire format back in).
//!
//! [`build_snapshot`] composes the wire [`SnapshotRecord`] from
//! [`comparable::build_snapshot_core`] (T03's single classification/layout
//! mapping pass, structurally incapable of holding a volatile field — see
//! that module's own doc comment) plus the handful of volatile fields
//! (`sequence`, `emitted_at`, every `*_age_secs`/`*_at`) it samples at this
//! call site, once, and nowhere else.

use std::hash::{Hash, Hasher};

use serde::Serialize;

use crate::health::{ClaudeState, HealthSnapshot, OpencodeState};
use crate::mosaic::report::HeaderCounts;
use crate::mosaic::view::State as ViewState;
use crate::naming::NamingClaimMap;
use crate::shell::window::Window;
use crate::snapshot::{
    AttentionState, NeedsKind, ObservationStatus, ProjectId, SessionId, SessionSnapshot, Timestamp,
};

use super::comparable;

/// R13's `schema_version` — bump only alongside a breaking field/type/
/// semantic change (R15).
pub const SCHEMA_VERSION: u32 = 3;

/// The five states a consumer can see (R22). `Unknown` is an explicit
/// unavailable-observation marker; while its evidence is inside the active
/// window it is rendered as itself and not folded into `Idle`, and once that
/// evidence has aged out the shared classifier emits `Idle` instead (T21 —
/// `shell::reclassify` decides, this enum only names the result).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionState {
    Running,
    NeedsYou,
    Idle,
    Stale,
    Unknown,
}

/// `NeedsYou`'s sub-state — mirrors `crate::snapshot::NeedsKind` and
/// `mosaic::view::State`'s `Question`/`Permission` split.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum NeedsKindDto {
    Nudge,
    Question,
    Permission,
}

impl From<NeedsKind> for NeedsKindDto {
    fn from(kind: NeedsKind) -> Self {
        match kind {
            NeedsKind::Nudge => NeedsKindDto::Nudge,
            NeedsKind::Question => NeedsKindDto::Question,
            NeedsKind::Permission => NeedsKindDto::Permission,
        }
    }
}

/// R18's active-window report. `All` is R8's "show all" (`shell::window::
/// Window::All`) — never reachable via the ordinary grow/shrink keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum WindowDto {
    Minutes { seconds: u64 },
    All,
}

impl WindowDto {
    /// `pub(crate)`: [`comparable::build_snapshot_core`] is this function's
    /// only other caller (T03).
    pub(crate) fn from_window(window: Window) -> Self {
        match window {
            Window::Minutes(minutes) => WindowDto::Minutes {
                seconds: u64::from(minutes) * 60,
            },
            Window::All => WindowDto::All,
        }
    }
}

/// R22's classification facet: the TUI-equivalent state, `NeedsYou`'s
/// sub-kind when applicable, and whether this session would appear in
/// `layout` (R47's regression-testing hook — the same non-`Idle` rule
/// `mosaic::view::build_projects`'s subagent filter and `mosaic::layout::
/// layout_body`'s tile-membership filter both already apply).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct ClassificationDto {
    pub state: SessionState,
    pub needs_kind: Option<NeedsKindDto>,
    pub visible: bool,
}

/// R19's project inventory entry. `id` is a stable opaque hash of the
/// project's canonical path (never the path itself — R31 forbids absolute
/// project paths); `name` is the same generated display name `layout`
/// shows for this project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct InventoryProjectDto {
    pub id: String,
    pub name: String,
}

/// R20/R21's session inventory entry — every discovered session, including
/// hidden, idle, and subagent ones. `id` is opaque (`"{harness}:{native_id}"`
/// — R31 forbids nothing about this shape, only about absolute paths and
/// internal fields); `last_activity_at`/`last_activity_age_secs` come from
/// `SessionSnapshot::last_updated`, the field `snapshot.rs` itself documents
/// as "source-authoritative activity" — not `attention`'s own display-
/// elapsed-time basis, which is a TUI rendering concern this DTO doesn't
/// carry.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct InventorySessionDto {
    pub id: String,
    pub source: String,
    pub project_id: String,
    pub parent_id: Option<String>,
    pub name: String,
    pub last_activity_at: i64,
    pub last_activity_age_secs: u64,
    pub created_at: i64,
    pub current_action: Option<String>,
    pub wire_title: Option<String>,
    pub model: Option<String>,
    pub recent_actions: Vec<String>,
    pub classification: ClassificationDto,
}

/// R28's aggregate counts. Shared shape for both `inventory.counts`
/// (`fold_counts` over every discovered record, R28 — `compute_header_counts`
/// can't produce this: it only ever sees `ProjectView.sessions`, never
/// `.subs`, so an idle subagent `build_projects` drops from its tree would
/// be uncounted) and `layout.counts` (`mosaic::compute_header_counts`
/// itself, via the `From<HeaderCounts>` impl below — same input shape, same
/// TUI aggregate semantics, R29, no reason to duplicate the fold).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct CountsDto {
    pub projects: usize,
    pub sessions: usize,
    pub running: usize,
    pub needs_you: usize,
    pub idle: usize,
    pub unknown: usize,
}

impl From<HeaderCounts> for CountsDto {
    /// `HeaderCounts` already folds `Stale` into its `idle` bucket
    /// (`mosaic::compute_header_counts`'s own match arm); this impl only
    /// combines `q` (Question) and `need` (NeedsYou/Permission) into one
    /// `needs_you` bucket, the same fold `dto`'s own [`fold_counts`] applies.
    fn from(hc: HeaderCounts) -> Self {
        CountsDto {
            projects: hc.projects,
            sessions: hc.sessions,
            running: hc.run,
            needs_you: hc.q + hc.need,
            idle: hc.idle,
            unknown: hc.unknown,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct InventoryDto {
    pub projects: Vec<InventoryProjectDto>,
    pub sessions: Vec<InventorySessionDto>,
    pub counts: CountsDto,
}

/// A nested subagent inside a layout session (R26). Carries no stable id —
/// `mosaic::view::SubagentView`, the type this is mapped from, carries none
/// either (only `nick`/`action`/`state`); a consumer that needs a subagent's
/// stable identity reads `inventory.sessions` instead.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LayoutSubagentDto {
    pub name: String,
    pub action: String,
    pub state: SessionState,
    pub needs_kind: Option<NeedsKindDto>,
}

/// R25/R26's top-level layout session entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LayoutSessionDto {
    pub id: String,
    pub name: String,
    pub state: SessionState,
    pub needs_kind: Option<NeedsKindDto>,
    pub current_action: Option<String>,
    pub subagents: Vec<LayoutSubagentDto>,
}

/// R24's layout project entry. Hidden inventory records (all-idle projects,
/// idle top-level sessions, idle subagents) are absent here (R27).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LayoutProjectDto {
    pub id: String,
    pub name: String,
    pub sessions: Vec<LayoutSessionDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LayoutDto {
    pub projects: Vec<LayoutProjectDto>,
    pub counts: CountsDto,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum OpencodeStateDto {
    SseLive,
    SseReconnecting,
    Unavailable,
}

impl From<OpencodeState> for OpencodeStateDto {
    fn from(state: OpencodeState) -> Self {
        match state {
            OpencodeState::SseLive => OpencodeStateDto::SseLive,
            OpencodeState::SseReconnecting => OpencodeStateDto::SseReconnecting,
            OpencodeState::Unavailable => OpencodeStateDto::Unavailable,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ClaudeStateDto {
    Listening,
    Unavailable,
}

impl From<ClaudeState> for ClaudeStateDto {
    fn from(state: ClaudeState) -> Self {
        match state {
            ClaudeState::Listening => ClaudeStateDto::Listening,
            ClaudeState::Unavailable => ClaudeStateDto::Unavailable,
        }
    }
}

/// R30's OpenCode health facet. `frame_at` is derived from the caller's own
/// `now` (epoch ms) minus `HealthSnapshot`'s monotonic `Duration` age —
/// `HealthSnapshot` itself carries no wall-clock timestamp (`std::time::Instant`
/// has none to give), so this is the DTO's own unit conversion, not a second
/// health derivation.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct OpencodeHealthDto {
    pub state: OpencodeStateDto,
    pub frame_age_secs: Option<u64>,
    pub frame_at: Option<i64>,
}

/// R30's Claude health facet. `envelope_age_secs`/`envelope_at` mirror
/// `HealthSnapshot::claude_envelope_age`'s own doc comment: telemetry only,
/// never a factor in `state`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct ClaudeHealthDto {
    pub state: ClaudeStateDto,
    pub envelope_age_secs: Option<u64>,
    pub envelope_at: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct HealthDto {
    pub opencode: OpencodeHealthDto,
    pub claude: ClaudeHealthDto,
}

/// The complete `type: "snapshot"` record (R13, R17).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SnapshotRecord {
    pub schema_version: u32,
    #[serde(rename = "type")]
    pub record_type: &'static str,
    pub sequence: u64,
    pub emitted_at: String,
    pub agentgrid_version: String,
    pub window: WindowDto,
    pub inventory: InventoryDto,
    pub layout: LayoutDto,
    pub health: HealthDto,
}

/// Builds one complete `snapshot` record (R17) from `sessions` (not yet
/// reclassified — [`comparable::build_snapshot_core`] runs
/// `shell::reclassify::reclassify` itself, exactly once, so every caller
/// gets the same window/liveness demotion), `naming` (already expected to
/// have claimed every session in `sessions`), the active `window`, an
/// already-derived `health`, the render-time clock `now`, the caller-owned
/// `sequence` counter (R13), and the running `agentgrid_version` string.
///
/// Composes the wire record from [`comparable::build_snapshot_core`] (the
/// single classification/layout mapping pass, T03) plus the volatile
/// fields — `sequence`, `emitted_at`, and every `*_age_secs`/`*_at` pair —
/// sampled here, at this call site, and nowhere else.
#[allow(clippy::too_many_arguments)]
pub fn build_snapshot(
    sessions: Vec<SessionSnapshot>,
    naming: &NamingClaimMap,
    window: Window,
    health: &HealthSnapshot,
    now: Timestamp,
    sequence: u64,
    agentgrid_version: &str,
) -> SnapshotRecord {
    let core =
        comparable::build_snapshot_core(sessions, naming, window, health, now, agentgrid_version);

    let inventory_sessions: Vec<InventorySessionDto> = core
        .inventory
        .sessions
        .into_iter()
        .map(|s| decorate_inventory_session(s, now))
        .collect();

    SnapshotRecord {
        schema_version: core.schema_version,
        record_type: core.record_type,
        sequence,
        emitted_at: iso8601(now),
        agentgrid_version: core.agentgrid_version,
        window: core.window,
        inventory: InventoryDto {
            projects: core.inventory.projects,
            sessions: inventory_sessions,
            counts: core.inventory.counts,
        },
        layout: core.layout,
        health: health_dto(&core.health, health, now),
    }
}

/// Adds the one volatile inventory field (`last_activity_age_secs`, R37/
/// R39) to an already-built [`comparable::InventorySessionCore`] — every
/// other field is a straight move, not a second derivation.
fn decorate_inventory_session(
    core: comparable::InventorySessionCore,
    now: Timestamp,
) -> InventorySessionDto {
    InventorySessionDto {
        id: core.id,
        source: core.source,
        project_id: core.project_id,
        parent_id: core.parent_id,
        name: core.name,
        last_activity_at: core.last_activity_at.epoch_millis(),
        last_activity_age_secs: elapsed_secs(now, core.last_activity_at),
        created_at: core.created_at.epoch_millis(),
        current_action: core.current_action,
        wire_title: core.wire_title,
        model: core.model,
        recent_actions: core.recent_actions,
        classification: core.classification,
    }
}

/// Maps the retained attention state and its observation marker to the
/// consumer-visible classification. `Unavailable` takes precedence over the
/// retained state so an unknown observation cannot leak as `running`/`idle`.
///
/// This is a translation, not a second classifier: `shell::reclassify` has
/// already bounded the marker, so an observation that has aged past the active
/// window arrives here as `Current` + `Idle` (T21) and only an in-window
/// uncertainty still reads as `unknown`.
pub(crate) fn from_observation(
    observation: ObservationStatus,
    attention: &AttentionState,
) -> (SessionState, Option<NeedsKindDto>) {
    if observation == ObservationStatus::Unavailable {
        return (SessionState::Unknown, None);
    }
    from_attention(attention)
}

/// `AttentionState`'s variant already *is* the classification (post-
/// `reclassify`, it carries every window/liveness judgment already made) —
/// this is a format translation into the DTO's public enum, not a second
/// classifier.
pub(crate) fn from_attention(attention: &AttentionState) -> (SessionState, Option<NeedsKindDto>) {
    match *attention {
        AttentionState::Running { .. } => (SessionState::Running, None),
        AttentionState::Stale { .. } => (SessionState::Stale, None),
        AttentionState::NeedsYou { kind, .. } => {
            (SessionState::NeedsYou, Some(NeedsKindDto::from(kind)))
        }
        AttentionState::Idle { .. } => (SessionState::Idle, None),
    }
}

/// Same translation as [`from_attention`], from `mosaic::view::State`
/// instead — the render-time model `build_projects` already computed.
/// `pub(crate)` for the same reason as [`from_attention`].
pub(crate) fn from_view_state(state: ViewState) -> (SessionState, Option<NeedsKindDto>) {
    match state {
        ViewState::Running => (SessionState::Running, None),
        ViewState::Stale => (SessionState::Stale, None),
        ViewState::Unknown => (SessionState::Unknown, None),
        ViewState::Idle => (SessionState::Idle, None),
        ViewState::NeedsYou => (SessionState::NeedsYou, Some(NeedsKindDto::Nudge)),
        ViewState::Question => (SessionState::NeedsYou, Some(NeedsKindDto::Question)),
        ViewState::Permission => (SessionState::NeedsYou, Some(NeedsKindDto::Permission)),
    }
}

/// Tallies `states` into a [`CountsDto`] for `inventory.counts` (R28) —
/// folding `NeedsYou`'s sub-kinds into one bucket and `Idle`/`Stale` into
/// one bucket, the same two folds `mosaic::compute_header_counts` applies
/// for the TUI header. Not reused for `layout.counts`: that one consumes
/// the exact same `&[ProjectView]` shape `compute_header_counts` already
/// does (see the `From<HeaderCounts>` impl on [`CountsDto`]), so calling it
/// directly is possible there and preferred over a second copy of this
/// fold. This function exists only because `compute_header_counts` can't
/// serve `inventory.counts`: it never looks at `ProjectView.subs`, so an
/// idle subagent `build_projects` already dropped from its tree would go
/// uncounted. `pub(crate)`: [`comparable::build_snapshot_core`] is the
/// caller (T03).
pub(crate) fn fold_counts(
    states: impl Iterator<Item = SessionState>,
    projects: usize,
) -> CountsDto {
    let mut counts = CountsDto {
        projects,
        ..CountsDto::default()
    };
    for state in states {
        counts.sessions += 1;
        match state {
            SessionState::Running => counts.running += 1,
            SessionState::NeedsYou => counts.needs_you += 1,
            SessionState::Idle | SessionState::Stale => counts.idle += 1,
            SessionState::Unknown => counts.unknown += 1,
        }
    }
    counts
}

/// Mirrors `mosaic::view`'s private `nickname_or_fallback` (same fallback
/// shape: truncate the raw harness-native id to 9 chars plus an ellipsis)
/// so a session's `inventory` name matches what `layout`/the TUI would show
/// for it even before this crate's naming wiring has claimed it. Not
/// FALLBACK-OK territory (nothing here is a caught failure) — a display
/// convenience duplicated because `view.rs`'s copy is private. `pub(crate)`:
/// [`comparable::build_snapshot_core`] is the caller (T03).
pub(crate) fn display_name(naming: &NamingClaimMap, session_id: &SessionId) -> String {
    if let Some(nickname) = naming.nickname_of(session_id) {
        return nickname.display_word();
    }
    let raw = &session_id.native_id;
    let truncated: String = raw.chars().take(9).collect();
    if raw.chars().count() > 9 {
        format!("{truncated}\u{2026}")
    } else {
        truncated
    }
}

/// `pub(crate)`: [`comparable::build_snapshot_core`] is the caller (T03).
pub(crate) fn session_identity(id: &SessionId) -> String {
    format!("{}:{}", id.harness.0, id.native_id)
}

/// A stable opaque id for a project — a hash of its canonical path, never
/// the path itself (R31 forbids absolute project paths in the schema).
/// `DefaultHasher::new()` uses fixed keys (unlike `HashMap`'s randomized
/// `RandomState`), so the same project hashes to the same id across
/// snapshots and across process restarts. `pub(crate)`: [`comparable::
/// build_snapshot_core`] is the caller (T03).
pub(crate) fn project_identity(id: &ProjectId) -> String {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    id.as_path().hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

fn elapsed_secs(now: Timestamp, then: Timestamp) -> u64 {
    (now.epoch_millis() - then.epoch_millis()).max(0) as u64 / 1000
}

fn health_dto(core: &comparable::HealthCore, health: &HealthSnapshot, now: Timestamp) -> HealthDto {
    HealthDto {
        opencode: OpencodeHealthDto {
            state: core.opencode.state,
            frame_age_secs: health.frame_age.map(|d| d.as_secs()),
            frame_at: health.frame_age.map(|d| epoch_millis_ago(now, d)),
        },
        claude: ClaudeHealthDto {
            state: core.claude.state,
            envelope_age_secs: health.claude_envelope_age.map(|d| d.as_secs()),
            envelope_at: health.claude_envelope_age.map(|d| epoch_millis_ago(now, d)),
        },
    }
}

fn epoch_millis_ago(now: Timestamp, age: std::time::Duration) -> i64 {
    now.epoch_millis() - age.as_millis() as i64
}

fn iso8601(now: Timestamp) -> String {
    chrono::DateTime::from_timestamp_millis(now.epoch_millis())
        .expect("epoch millis within chrono's representable range")
        .to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

/// The complete `type: "error"` record (T06, R8/R9/R13/R49). Carries the
/// same envelope every other record type carries, plus a free-form
/// diagnostic `message` — the contract judges a message string sufficient;
/// no structured error taxonomy is required. `message` is diagnostic text
/// for a human/log, not a state field, so it is not subject to R31's
/// forbidden-category exclusions the way [`InventorySessionDto`] etc. are.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ErrorRecord {
    pub schema_version: u32,
    #[serde(rename = "type")]
    pub record_type: &'static str,
    pub sequence: u64,
    pub emitted_at: String,
    pub agentgrid_version: String,
    pub message: String,
}

/// Builds one `error` record (R8: startup/pairing failure; R9: unrecoverable
/// runtime failure). `now` is the caller's own render-time clock, sampled
/// once by the caller — same convention as [`build_snapshot`]'s `now`
/// parameter, not a second time source.
pub fn build_error(
    sequence: u64,
    agentgrid_version: &str,
    message: String,
    now: Timestamp,
) -> ErrorRecord {
    ErrorRecord {
        schema_version: SCHEMA_VERSION,
        record_type: "error",
        sequence,
        emitted_at: iso8601(now),
        agentgrid_version: agentgrid_version.to_string(),
        message,
    }
}

/// The complete `type: "shutdown"` record (T07, R11/R13). Carries only the
/// R13 envelope — a graceful stop has no diagnostic payload the way an
/// `error` record's `message` does; the record's mere presence, as the
/// stream's last line, is the signal a consumer needs to distinguish a
/// graceful stop from a silently closed stream.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ShutdownRecord {
    pub schema_version: u32,
    #[serde(rename = "type")]
    pub record_type: &'static str,
    pub sequence: u64,
    pub emitted_at: String,
    pub agentgrid_version: String,
}

/// Builds one `shutdown` record (R11: emitted on SIGINT/SIGTERM before the
/// process exits 0). `now`/`sequence`/`agentgrid_version` follow the same
/// caller-samples-once convention as [`build_snapshot`] and [`build_error`].
pub fn build_shutdown(sequence: u64, agentgrid_version: &str, now: Timestamp) -> ShutdownRecord {
    ShutdownRecord {
        schema_version: SCHEMA_VERSION,
        record_type: "shutdown",
        sequence,
        emitted_at: iso8601(now),
        agentgrid_version: agentgrid_version.to_string(),
    }
}

// Tests live inline (not in a separate `dto_tests.rs`, unlike this crate's
// usual `#[path = "..._tests.rs"]` convention) — the task contract's
// Boundaries name exactly `dto.rs` and `mod.rs` as this task's owned files.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::naming::LiveSession;
    use crate::snapshot::{HarnessKind, LivenessBasis, OpenAuthority, Usage};
    use std::path::PathBuf;
    use std::time::Duration;

    const OPENCODE: HarnessKind = HarnessKind("opencode");
    const CLAUDE: HarnessKind = HarnessKind("claude");

    fn session(
        harness: HarnessKind,
        id: &str,
        project: &str,
        parent: Option<&str>,
        attention: AttentionState,
        created_at_ms: i64,
        last_updated_ms: i64,
    ) -> SessionSnapshot {
        SessionSnapshot {
            session_id: SessionId::new(harness, id),
            project_id: ProjectId::from_canonical(PathBuf::from(project)),
            parent_id: parent.map(|p| SessionId::new(harness, p)),
            observation: ObservationStatus::Current,
            attention,
            current_action: Some(format!("editing: {id}.rs")),
            wire_title: Some(format!("{id} title")),
            model: Some("claude-sonnet-5".to_string()),
            usage: Some(Usage {
                input_tokens: 100,
                output_tokens: 50,
                cache_read_tokens: 0,
                cache_creation_tokens: 0,
                reasoning_tokens: 0,
            }),
            final_assistant_text: Some("here is the final answer".to_string()),
            last_user_prompt: Some("please fix the bug".to_string()),
            files_touched: vec!["src/lib.rs".to_string()],
            recent_actions: vec!["reading: a.rs".to_string()],
            created_at: Timestamp::from_epoch_millis(created_at_ms),
            last_updated: Timestamp::from_epoch_millis(last_updated_ms),
        }
    }

    fn claimed_naming(sessions: &[SessionSnapshot]) -> NamingClaimMap {
        let mut naming = NamingClaimMap::new();
        let live = sessions
            .iter()
            .map(|s| LiveSession {
                project_id: s.project_id.clone(),
                session_id: s.session_id.clone(),
                created_at: s.created_at,
            })
            .collect();
        naming.claim_batch(live);
        naming
    }

    fn fixture_health() -> HealthSnapshot {
        HealthSnapshot {
            opencode_state: OpencodeState::SseLive,
            claude_state: ClaudeState::Listening,
            omp_state: crate::health::OmpState::Listening,
            frame_age: Some(Duration::from_secs(3)),
            claude_envelope_age: None,
        }
    }

    /// A lease that expired with no honest close evidence — the shape
    /// `AttentionState::Stale` carries (its own doc comment: "Only ever
    /// produced by `shell::reclassify`'s render-time demotion"). Built
    /// directly here, the same way `AttentionState::running_at` builds a
    /// fixture `Running` value, rather than routing through a real
    /// `SessionMachine`: this test exercises `dto`'s own mapping of an
    /// already-classified `Stale` value, not the liveness judgment itself
    /// (that's `shell::reclassify_lease_tests.rs`'s job, already covered
    /// there). The exact `max_lifetime_millis`/`last_activity_at` values
    /// are irrelevant to this test — `from_attention` never calls
    /// `.category()`, it only matches on the `Stale` variant — but are kept
    /// internally consistent (an actually-expired lease) so the fixture
    /// reads honestly.
    fn stale_liveness(turn_started: Timestamp) -> LivenessBasis {
        // A lease-bound turn is event-attested work; it is `Stale` here only
        // because its lease expired. `from_attention` never reads either fact
        // — it matches the variant — but the fixture stays honest.
        LivenessBasis::new(
            true,
            turn_started,
            None,
            false,
            Some(60_000),
            Some(OpenAuthority::EventAttested),
        )
    }
    #[test]
    fn unavailable_observation_maps_to_unknown_dto_state() {
        let (mut snapshot, _) = (
            session(
                OPENCODE,
                "unknown",
                "/tmp/proj",
                None,
                AttentionState::Idle {
                    last_update: Timestamp::from_epoch_millis(0),
                },
                0,
                0,
            ),
            (),
        );
        snapshot.observation = ObservationStatus::Unavailable;
        assert_eq!(
            from_observation(snapshot.observation, &snapshot.attention),
            (SessionState::Unknown, None)
        );
    }

    /// One project (opencode) with a running top-level session carrying a
    /// running subagent and an idle subagent, plus an idle top-level
    /// session and a stale top-level session; a second project (claude)
    /// with a needs-you/question session and a needs-you/permission
    /// session. Exercises multi-project, multi-subagent, mixed-state
    /// mapping (all four `SessionState` values, both `NeedsKind` sub-states
    /// that carry a distinct DTO shape) in one fixture.
    fn multi_project_fixture() -> (Vec<SessionSnapshot>, Timestamp) {
        let now = Timestamp::from_epoch_millis(1_000_000);
        let sessions = vec![
            session(
                OPENCODE,
                "parent-1",
                "/tmp/proj-a",
                None,
                AttentionState::running_at(Timestamp::from_epoch_millis(900_000)),
                800_000,
                950_000,
            ),
            session(
                OPENCODE,
                "child-running",
                "/tmp/proj-a",
                Some("parent-1"),
                AttentionState::running_at(Timestamp::from_epoch_millis(920_000)),
                810_000,
                960_000,
            ),
            session(
                OPENCODE,
                "child-idle",
                "/tmp/proj-a",
                Some("parent-1"),
                AttentionState::Idle {
                    last_update: Timestamp::from_epoch_millis(850_000),
                },
                815_000,
                850_000,
            ),
            session(
                OPENCODE,
                "idle-top-level",
                "/tmp/proj-a",
                None,
                AttentionState::Idle {
                    last_update: Timestamp::from_epoch_millis(700_000),
                },
                600_000,
                700_000,
            ),
            session(
                OPENCODE,
                "stale-top-level",
                "/tmp/proj-a",
                None,
                AttentionState::Stale {
                    turn_started: Timestamp::from_epoch_millis(870_000),
                    liveness: stale_liveness(Timestamp::from_epoch_millis(870_000)),
                    turn_start_is_exact: true,
                },
                850_000,
                980_000,
            ),
            session(
                CLAUDE,
                "question-1",
                "/tmp/proj-b",
                None,
                AttentionState::needs_you_at(
                    NeedsKind::Question,
                    Timestamp::from_epoch_millis(940_000),
                ),
                900_000,
                940_000,
            ),
            session(
                CLAUDE,
                "permission-1",
                "/tmp/proj-b",
                None,
                AttentionState::needs_you_at(
                    NeedsKind::Permission,
                    Timestamp::from_epoch_millis(945_000),
                ),
                905_000,
                945_000,
            ),
        ];
        (sessions, now)
    }

    #[test]
    fn mapping_is_faithful_for_multi_project_multi_subagent_fixture() {
        let (sessions, now) = multi_project_fixture();
        let naming = claimed_naming(&sessions);

        let record = build_snapshot(
            sessions,
            &naming,
            Window::Minutes(15),
            &fixture_health(),
            now,
            1,
            "0.1.0-test",
        );

        assert_eq!(record.schema_version, 3);
        assert_eq!(record.record_type, "snapshot");
        assert_eq!(record.sequence, 1);

        // Inventory: every discovered session present, including the idle
        // subagent that `build_projects` drops from its own tree.
        assert_eq!(record.inventory.sessions.len(), 7);
        assert_eq!(record.inventory.projects.len(), 2);
        let idle_sub = record
            .inventory
            .sessions
            .iter()
            .find(|s| s.id == "opencode:child-idle")
            .expect("idle subagent must still appear in inventory");
        assert_eq!(idle_sub.classification.state, SessionState::Idle);
        assert!(!idle_sub.classification.visible);
        assert_eq!(
            idle_sub.parent_id.as_deref(),
            Some("opencode:parent-1"),
            "parent relationship must be preserved"
        );

        let running_parent = record
            .inventory
            .sessions
            .iter()
            .find(|s| s.id == "opencode:parent-1")
            .unwrap();
        assert_eq!(running_parent.classification.state, SessionState::Running);
        assert!(running_parent.classification.visible);
        assert_eq!(running_parent.last_activity_at, 950_000);
        assert_eq!(running_parent.last_activity_age_secs, 50); // (1_000_000-950_000)/1000

        let stale = record
            .inventory
            .sessions
            .iter()
            .find(|s| s.id == "opencode:stale-top-level")
            .expect("stale session must appear in inventory");
        assert_eq!(
            stale.classification.state,
            SessionState::Stale,
            "a Stale attention must map to SessionState::Stale, not Idle"
        );
        assert!(
            stale.classification.visible,
            "Stale stays tiled/visible in the TUI, unlike Idle"
        );

        let question = record
            .inventory
            .sessions
            .iter()
            .find(|s| s.id == "claude:question-1")
            .unwrap();
        assert_eq!(question.classification.state, SessionState::NeedsYou);
        assert_eq!(
            question.classification.needs_kind,
            Some(NeedsKindDto::Question)
        );
        assert_eq!(question.source, "claude");

        let permission = record
            .inventory
            .sessions
            .iter()
            .find(|s| s.id == "claude:permission-1")
            .expect("permission session must appear in inventory");
        assert_eq!(permission.classification.state, SessionState::NeedsYou);
        assert_eq!(
            permission.classification.needs_kind,
            Some(NeedsKindDto::Permission)
        );

        // Layout: the idle top-level session and idle subagent are absent;
        // TUI order/nesting is preserved. The Stale session stays tiled.
        assert_eq!(record.layout.projects.len(), 2, "no all-idle project here");
        let proj_a = &record.layout.projects[0];
        assert_eq!(
            proj_a.sessions.len(),
            2,
            "idle top-level session excluded, running + stale kept"
        );
        let parent = &proj_a.sessions[0];
        assert_eq!(parent.id, "opencode:parent-1");
        assert_eq!(
            parent.subagents.len(),
            1,
            "idle subagent excluded, running subagent kept"
        );
        assert_eq!(parent.subagents[0].state, SessionState::Running);
        assert_eq!(proj_a.sessions[1].id, "opencode:stale-top-level");
        assert_eq!(proj_a.sessions[1].state, SessionState::Stale);

        let proj_b = &record.layout.projects[1];
        assert_eq!(proj_b.sessions.len(), 2);
        assert_eq!(proj_b.sessions[0].state, SessionState::NeedsYou);
        assert_eq!(proj_b.sessions[0].needs_kind, Some(NeedsKindDto::Question));
        assert_eq!(proj_b.sessions[1].state, SessionState::NeedsYou);
        assert_eq!(
            proj_b.sessions[1].needs_kind,
            Some(NeedsKindDto::Permission)
        );

        // Counts: layout tallies top-level sessions only (parent-1,
        // idle-top-level, stale-top-level, question-1, permission-1 = 5;
        // matches compute_header_counts semantics, subagents excluded).
        assert_eq!(record.layout.counts.projects, 2);
        assert_eq!(record.layout.counts.sessions, 5);
        assert_eq!(record.layout.counts.running, 1);
        assert_eq!(record.layout.counts.needs_you, 2);
        assert_eq!(
            record.layout.counts.idle, 2,
            "Stale folds into the idle aggregate bucket, same as the TUI header"
        );

        // Inventory counts include every record: 7 sessions, 2 running
        // (parent + running child), 2 needs-you (question + permission), 3
        // idle (idle child + idle top-level + stale top-level).
        assert_eq!(record.inventory.counts.sessions, 7);
        assert_eq!(record.inventory.counts.running, 2);
        assert_eq!(record.inventory.counts.needs_you, 2);
        assert_eq!(record.inventory.counts.idle, 3);
    }

    #[test]
    fn all_idle_project_is_present_in_inventory_but_absent_from_layout() {
        let now = Timestamp::from_epoch_millis(1_000_000);
        let sessions = vec![session(
            OPENCODE,
            "only-idle",
            "/tmp/all-idle-proj",
            None,
            AttentionState::Idle {
                last_update: Timestamp::from_epoch_millis(500_000),
            },
            400_000,
            500_000,
        )];
        let naming = claimed_naming(&sessions);

        let record = build_snapshot(
            sessions,
            &naming,
            Window::Minutes(15),
            &fixture_health(),
            now,
            2,
            "0.1.0-test",
        );

        assert_eq!(record.inventory.sessions.len(), 1);
        assert_eq!(record.inventory.projects.len(), 1);
        assert!(
            record.layout.projects.is_empty(),
            "an all-idle project must be excluded from layout entirely (R27)"
        );
    }

    #[test]
    fn schema_version_serializes_as_3() {
        let (sessions, now) = multi_project_fixture();
        let naming = claimed_naming(&sessions);
        let record = build_snapshot(
            sessions,
            &naming,
            Window::Minutes(15),
            &fixture_health(),
            now,
            1,
            "0.1.0-test",
        );

        let value = serde_json::to_value(&record).expect("serialize snapshot record");
        assert_eq!(value["schema_version"], 3);
        assert_eq!(value["type"], "snapshot");
    }

    /// R31: prompts, transcript bodies, tool payloads, raw upstream events,
    /// token/quota details, absolute project paths, geometry, coordinates,
    /// colors, and internal lease fields must never appear anywhere in the
    /// serialized tree — checked structurally against the real serializer
    /// output, not just by type-level absence.
    #[test]
    fn r31_forbidden_fields_are_absent_from_serialized_output() {
        let (sessions, now) = multi_project_fixture();
        let naming = claimed_naming(&sessions);
        let record = build_snapshot(
            sessions,
            &naming,
            Window::Minutes(15),
            &fixture_health(),
            now,
            1,
            "0.1.0-test",
        );

        let value = serde_json::to_value(&record).expect("serialize snapshot record");
        let mut keys = std::collections::HashSet::new();
        collect_keys(&value, &mut keys);

        let forbidden = [
            "prompt",
            "prompts",
            "last_user_prompt",
            "final_assistant_text",
            "transcript",
            "tool_payload",
            "tool_payloads",
            "raw_event",
            "raw_events",
            "usage",
            "input_tokens",
            "output_tokens",
            "token",
            "tokens",
            "quota",
            "files_touched",
            "path",
            "project_path",
            "x",
            "y",
            "width",
            "height",
            "color",
            "colour",
            "turn_open",
            "tool_open",
            "liveness",
            "max_lifetime_millis",
        ];
        for field in forbidden {
            assert!(
                !keys.contains(field),
                "forbidden field `{field}` present in serialized snapshot"
            );
        }

        // Direct positive check: the project id in the wire output must not
        // contain the fixture's own absolute path.
        let json_text = serde_json::to_string(&value).unwrap();
        assert!(
            !json_text.contains("/tmp/proj-a") && !json_text.contains("/tmp/proj-b"),
            "absolute project path leaked into serialized output"
        );
    }

    /// T06/R13: an `error` record carries the same envelope shape every
    /// other record type carries (schema_version, type, sequence,
    /// emitted_at, agentgrid_version), plus `message`.
    #[test]
    fn build_error_produces_the_r13_envelope() {
        let now = Timestamp::from_epoch_millis(1_000_000);
        let record = build_error(
            3,
            "0.1.0-test",
            "adapter channel disconnected".to_string(),
            now,
        );

        assert_eq!(record.schema_version, 3);
        assert_eq!(record.record_type, "error");
        assert_eq!(record.sequence, 3);
        assert_eq!(record.agentgrid_version, "0.1.0-test");
        assert_eq!(record.message, "adapter channel disconnected");

        let value = serde_json::to_value(&record).expect("serialize error record");
        assert_eq!(value["schema_version"], 3);
        assert_eq!(value["type"], "error");
        assert_eq!(value["sequence"], 3);
        assert!(value["emitted_at"].as_str().is_some_and(|s| !s.is_empty()));
        assert_eq!(value["message"], "adapter channel disconnected");
    }

    /// T07/R11/R13: a `shutdown` record carries the same envelope shape
    /// every other record type carries (schema_version, type, sequence,
    /// emitted_at, agentgrid_version), and nothing else.
    #[test]
    fn build_shutdown_produces_the_r13_envelope() {
        let now = Timestamp::from_epoch_millis(1_000_000);
        let record = build_shutdown(4, "0.1.0-test", now);

        assert_eq!(record.schema_version, 3);
        assert_eq!(record.record_type, "shutdown");
        assert_eq!(record.sequence, 4);
        assert_eq!(record.agentgrid_version, "0.1.0-test");

        let value = serde_json::to_value(&record).expect("serialize shutdown record");
        assert_eq!(value["schema_version"], 3);
        assert_eq!(value["type"], "shutdown");
        assert_eq!(value["sequence"], 4);
        assert!(value["emitted_at"].as_str().is_some_and(|s| !s.is_empty()));
    }

    fn collect_keys(value: &serde_json::Value, into: &mut std::collections::HashSet<String>) {
        match value {
            serde_json::Value::Object(map) => {
                for (k, v) in map {
                    into.insert(k.clone());
                    collect_keys(v, into);
                }
            }
            serde_json::Value::Array(items) => {
                for v in items {
                    collect_keys(v, into);
                }
            }
            _ => {}
        }
    }
}
