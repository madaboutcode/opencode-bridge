//! Builds the render-time view model the ladder/layout/render modules
//! consume, from T09's real [`SessionSnapshot`]s and T10's real
//! [`NamingClaimMap`] — this is the module that plays the role the spike's
//! `fixture.rs` played, except its input is real adapter/naming data
//! instead of hand-written fixtures (T11 contract: "replace the spike's
//! fixture data source with T09's `Session` type and T10's naming output").
//!
//! Nothing here knows about any harness's wire shapes — it reads only
//! `crate::snapshot`'s public types and `crate::naming`'s public output
//! (T11 contract, acceptance criterion 6).

use std::collections::HashMap;

use crate::naming::NamingClaimMap;
use crate::snapshot::{
    AttentionState, NeedsKind, ObservationStatus, ProjectId, SessionId, SessionSnapshot, Timestamp,
};

/// The six states a session card renders as. `Question` and `Permission`
/// are `NeedsYou`'s sub-states, split out here because `layout.md`'s
/// content-regime table and R5.6's priority order treat `Question` as
/// functionally distinct (`visuals.md` R6.7); `Permission` (its own
/// color/glyph/word landed 2026-09-07 from the visual spike) gets its own
/// identity so a session blocked on a
/// permission prompt renders distinctly from a plain question or nudge.
///
/// `Stale` (`tasks/2026-09-10-liveness-lease/PLAN.md` follow-up: "surface
/// `Category::Stale` as a visible display state instead of hiding it as
/// Idle") is a `Running` badge whose per-session liveness lease
/// (`session_state::machine::SessionMachine`'s `max_lifetime_millis`)
/// expired with no honest close evidence — a push-only harness (Claude)
/// stopped confirming activity, not a session that genuinely finished.
/// Unlike `Idle`, a `Stale` tile stays tiled (every `!= State::Idle` filter
/// in `layout.rs`/`view.rs` already includes it by construction) so the user
/// can still see and act on it, just with a visibly different badge from a
/// healthy `Running` one.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    Question,
    Permission,
    NeedsYou,
    Running,
    Stale,
    Unknown,
    Idle,
}

#[derive(Clone, Debug)]
pub struct SubagentView {
    pub nick: String,
    pub action: String,
    /// Same attention/observation model as a top-level `SessionView` — a
    /// subagent is itself a full session (`client.md` R1.5) and carries its
    /// own `AttentionState` plus observation marker. Rendered as a per-line
    /// glyph/color in `ladder.rs::subagent_line`, and used here to priority-sort
    /// the list (`build_projects`'s subagent-mapping step) so a `Question`
    /// subagent buried behind three `Running` ones isn't missed.
    pub state: State,
}

/// One top-level session, ready for the layout/ladder/render modules.
/// Elapsed-time (`age`) is a string because the ladder only ever displays
/// it — but it is computed fresh by [`build_projects`] from T09's stored
/// timestamp on every call, per the correct basis for this session's state
/// (T11 contract, acceptance criterion 4): never cached, never baked into
/// anything stored across frames.
#[derive(Clone, Debug)]
pub struct SessionView {
    pub session_id: SessionId,
    pub nick: String,
    pub title: String,
    pub state: State,
    pub age: String,
    pub age_secs: u64,
    /// Whole minutes waited, for `needs-you`/`question` sessions only —
    /// R5.6's "longest-waiting needs-you" priority tier reads this.
    pub wait_m: Option<u32>,
    pub action: Option<String>,
    pub subs: Vec<SubagentView>,
    pub recent: Vec<String>,
    pub files: Vec<String>,
    pub assistant_text: String,
    pub user_prompt: String,
    /// Rolling 12-bucket change counts feeding the handle row's sparkline
    /// (`tasks/2026-09-06-dashboard-activity-sparkline.design.md` §3–§4),
    /// oldest first. All-default (own=0, subs=0) cells when the caller's
    /// activity map has no entry for this session (a subagent, or a
    /// session with no recorded history yet).
    pub activity: [super::ActivityCell; super::ACTIVITY_BUCKETS],
}

#[derive(Clone, Debug)]
pub struct ProjectView {
    pub project_id: ProjectId,
    pub name: String,
    /// Top-level sessions only — subagents are folded into their parent's
    /// `subs` list, never a second entry here (`layout.md` R5.1/R5.6).
    pub sessions: Vec<SessionView>,
}

impl ProjectView {
    pub fn is_all_idle(&self) -> bool {
        !self.sessions.is_empty() && self.sessions.iter().all(|s| s.state == State::Idle)
    }
}

/// Formats an elapsed duration the way `layout.md`'s regime table expects
/// (`9m`, `45s`, `2h`). `now` is always the caller's current render-time
/// clock reading, never a value read from the snapshot itself.
pub fn format_elapsed(now: Timestamp, then: Timestamp) -> String {
    let secs = elapsed_secs(now, then);
    if secs < 60 {
        format!("{secs}s")
    } else if secs < 3600 {
        format!("{}m", secs / 60)
    } else {
        format!("{}h", secs / 3600)
    }
}

fn elapsed_secs(now: Timestamp, then: Timestamp) -> u64 {
    (now.epoch_millis() - then.epoch_millis()).max(0) as u64 / 1000
}

/// FALLBACK-OK: no spec or contract enumerates "a session T11 is asked to
/// render has no naming claim" — neither `visuals.md` R6.8 nor T10's
/// contract says who is responsible for calling `claim_batch`/
/// `claim_session` for a *subagent* session specifically, and T11's own
/// contract limits it to reading T10's public output, never driving
/// claiming itself. This is a genuine cross-task gap between T10 and T12's
/// eventual wiring, not a state this module can resolve — flagged in the
/// T11 report rather than silently designed around. The choice made here
/// (fall back to the session's own harness-native id, still
/// harness-agnostic since T09 already handed it to us as an opaque string)
/// is deliberately non-crashing: T12 calls this render path every frame,
/// so panicking over a missing cosmetic nickname would take down the
/// entire dashboard on every redraw rather than degrade one label.
fn nickname_or_fallback(naming: &NamingClaimMap, session_id: &SessionId) -> String {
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

/// Derives a display name for a project from its identity path — the last
/// path component, or the full path if it has none (e.g. `/`). Pure path
/// manipulation, no opencode knowledge: nothing upstream of this module
/// hands T11 a project display name, so this is T11's own within-scope
/// choice for turning `ProjectId` into the text `layout.md`'s region tag
/// shows.
fn project_display_name(id: &ProjectId) -> String {
    id.as_path()
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| id.as_path().to_string_lossy().into_owned())
}

/// Turns any session's wire attention into the 4-state render model, the
/// elapsed-time basis timestamp, and (for `NeedsYou`/`Question` only) whole
/// minutes waited. Shared by top-level sessions and subagents alike — a
/// subagent's `SessionSnapshot` carries the same `AttentionState` shape
/// (`client.md` R1.5: a subagent is an ordinary session).
fn resolve_state(
    attention: AttentionState,
    observation: ObservationStatus,
    now: Timestamp,
) -> (State, Timestamp, Option<u32>, bool) {
    if observation == ObservationStatus::Unavailable {
        return (State::Unknown, now, None, false);
    }
    match attention {
        // `liveness` is T01c's opaque carrier for `shell::reclassify`'s
        // render-time demotion, already resolved before a snapshot reaches
        // this module (`shell::app::render` calls `reclassify` first) — this
        // function only ever needs the display-elapsed-time basis.
        //
        // `turn_start_is_exact` (R4's display-honesty requirement): `false`
        // means `turn_started` is opencode's `FirstObservedOpen` basis, a
        // lower bound, not a real turn start — `session_view` withholds the
        // displayed duration rather than render a number the harness never
        // reported.
        AttentionState::Running {
            turn_started,
            turn_start_is_exact,
            ..
        } => (State::Running, turn_started, None, turn_start_is_exact),
        AttentionState::Stale {
            turn_started,
            turn_start_is_exact,
            ..
        } => (State::Stale, turn_started, None, turn_start_is_exact),
        AttentionState::NeedsYou {
            kind, turn_ended, ..
        } => {
            let state = match kind {
                NeedsKind::Question => State::Question,
                NeedsKind::Permission => State::Permission,
                NeedsKind::Nudge => State::NeedsYou,
            };
            let minutes = (elapsed_secs(now, turn_ended) / 60) as u32;
            (state, turn_ended, Some(minutes), true)
        }
        AttentionState::Idle { last_update } => (State::Idle, last_update, None, true),
    }
}

/// Lower sorts first: `Question`/`Permission` (most urgent, tied — both were
/// the same `question: true` state before `NeedsKind` split them, and the
/// scoping gate kept that tie: no new prioritization for permission,
/// `layout.md` R5.6 documents it) through `Idle` (least). Used only to
/// order a project's
/// subagent list by how much it needs a human's attention — never to order
/// top-level sessions, which follow `layout.md` R5.6's own priority rule
/// elsewhere.
fn state_urgency(state: State) -> u8 {
    match state {
        State::Question | State::Permission => 0,
        State::NeedsYou => 1,
        State::Running => 2,
        State::Unknown => 3,
        State::Stale => 4,
        State::Idle => 5,
    }
}

fn session_view(
    snap: &SessionSnapshot,
    naming: &NamingClaimMap,
    now: Timestamp,
    subs: Vec<SubagentView>,
    activity: [super::ActivityCell; super::ACTIVITY_BUCKETS],
) -> SessionView {
    let (state, basis, wait_m, basis_is_exact) =
        resolve_state(snap.attention, snap.observation, now);

    SessionView {
        session_id: snap.session_id.clone(),
        nick: nickname_or_fallback(naming, &snap.session_id),
        title: snap.wire_title.clone().unwrap_or_default(),
        state,
        // R4's display-honesty requirement: an inexact basis (opencode's
        // `FirstObservedOpen`) withholds the duration entirely rather than
        // render a number derived from REST-observation/connect time as if
        // it were the real elapsed turn time — a qualified `≥Nm` was
        // considered and rejected (advisor ruling, 2026-09-19): it still
        // leaves every session discovered in the same connect burst showing
        // an identical number, which is the actual reported harm. `age_secs`
        // stays a real elapsed-since-basis value regardless — it drives
        // internal freshness/animation logic (`block.rs`'s `FRESH_SECS`
        // check), never shown to the user as text.
        age: if basis_is_exact {
            format_elapsed(now, basis)
        } else {
            String::new()
        },
        age_secs: elapsed_secs(now, basis),
        wait_m,
        action: snap.current_action.clone(),
        subs,
        recent: snap.recent_actions.clone(),
        files: snap.files_touched.clone(),
        assistant_text: snap.final_assistant_text.clone().unwrap_or_default(),
        user_prompt: snap.last_user_prompt.clone().unwrap_or_default(),
        activity,
    }
}

/// Groups `sessions` into projects, top-level sessions only, in
/// first-appearance order within `sessions` itself (`layout.md` R5.1:
/// "projects are always packed in first-appearance order"). This module
/// keeps no state across calls — every call is a fresh grouping of exactly
/// what's handed in this time (R5.4: full recompute, no caching), so
/// "first appearance" means first appearance in this call's slice, not
/// anything remembered from a previous frame; ordering stability across
/// frames is therefore the caller's responsibility (whatever stable order
/// it hands sessions in), not something this function tracks.
///
/// Subagent sessions (`parent_id.is_some()`) never become a `ProjectView`
/// entry of their own; they're folded into their parent's `subs` list.
pub fn build_projects(
    sessions: &[SessionSnapshot],
    naming: &NamingClaimMap,
    now: Timestamp,
    activity: &HashMap<SessionId, [super::ActivityCell; super::ACTIVITY_BUCKETS]>,
) -> Vec<ProjectView> {
    let mut children: HashMap<&SessionId, Vec<&SessionSnapshot>> = HashMap::new();
    for s in sessions {
        if let Some(parent) = &s.parent_id {
            children.entry(parent).or_default().push(s);
        }
    }

    let mut order: Vec<ProjectId> = Vec::new();
    let mut by_id: HashMap<ProjectId, ProjectView> = HashMap::new();

    for s in sessions {
        if s.parent_id.is_some() {
            continue;
        }

        let subs = children
            .get(&s.session_id)
            .map(|kids| {
                // A subagent's own `Idle` means its turn ended with nothing
                // pending — it's done, not "waiting" or otherwise relevant
                // right now. Unlike a top-level session (R3.2: idle stays
                // visible as context), a subagent has no chip/tile of its
                // own to shrink into — the only display is this text line —
                // so an idle one is dropped rather than shown smaller.
                // Without this, a long-lived parent accumulates every
                // tombstones a session when it vanishes from its own list,
                // not when it goes idle.
                let mut views: Vec<SubagentView> = kids
                    .iter()
                    .filter_map(|k| {
                        let (state, _, _, _) = resolve_state(k.attention, k.observation, now);
                        if state == State::Idle {
                            return None;
                        }
                        Some(SubagentView {
                            nick: k
                                .wire_title
                                .clone()
                                .unwrap_or_else(|| nickname_or_fallback(naming, &k.session_id)),
                            action: k.current_action.clone().unwrap_or_default(),
                            state,
                        })
                    })
                    .collect();
                // Stable sort: ties (same state) keep spawn order, since
                // `kids` was built by a single pass over `sessions` in its
                // given order. Most-urgent-first so a lone Question isn't
                // buried below several Running lines when tile height only
                // has room to show the top one or two (`ladder.rs`).
                views.sort_by_key(|v| state_urgency(v.state));
                views
            })
            .unwrap_or_default();

        let session_activity = activity
            .get(&s.session_id)
            .copied()
            .unwrap_or([super::ActivityCell::default(); super::ACTIVITY_BUCKETS]);
        let view = session_view(s, naming, now, subs, session_activity);

        by_id
            .entry(s.project_id.clone())
            .or_insert_with(|| {
                order.push(s.project_id.clone());
                ProjectView {
                    project_id: s.project_id.clone(),
                    name: project_display_name(&s.project_id),
                    sessions: Vec::new(),
                }
            })
            .sessions
            .push(view);
    }

    order
        .into_iter()
        .map(|id| {
            by_id
                .remove(&id)
                .expect("every ordered id was just inserted")
        })
        .collect()
}

#[cfg(test)]
#[path = "view_tests.rs"]
mod tests;
