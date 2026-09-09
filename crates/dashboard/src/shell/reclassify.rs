//! R3/R3.1's active-window reclassification (`docs/specs/dashboard/
//! overview.md` R3) — deliberately *not* T09's job. `snapshot.rs`'s own doc
//! comment on `AttentionState::Idle` says so directly: adapters may construct
//! `Idle` (Claude does so when it has no turn facts), while the active-window `W`
//! is a core/T12-owned, keyboard-adjustable setting the adapter has no
//! visibility into. This module is that core-side computation: it turns a
//! stale `Running`/`NeedsYou` session into `Idle`, based on
//! `SessionSnapshot::last_updated` — never `attention`'s own timestamp
//! basis (turn-start/turn-end). Adapters populate that field from their
//! authoritative source activity or an eligible synthetic heartbeat.

use std::collections::HashMap;

use crate::shell::window::Window;
use crate::snapshot::{AttentionState, SessionId, SessionSnapshot, Timestamp};

/// Reclassifies `sessions` for this frame's render call. Under
/// `Window::All` (R8's `a`), every session counts as active regardless of
/// age — nothing is reclassified. Under `Window::Minutes(w)`, a session
/// becomes `Idle` when its *effective* last-updated time is more than `w`
/// minutes older than `now`; everything else (including a session already
/// inside the window) is returned unchanged.
///
/// For a top-level session, "effective" is the newer of its own
/// `last_updated` and its freshest subagent's `last_updated` — not just its
/// own. Opencode never bumps a parent session's own `updated` field when a
/// subagent under it does work; only the child's own record moves. Without
/// this, a parent whose own turn has sat untouched for well over `w` gets
/// marked `Idle` even while a subagent it spawned is genuinely active right
/// now — and an `Idle` top-level session is excluded from tile packing
/// entirely (`layout.md` R5.2), silently hiding that live subagent along
/// with it. This only widens what counts as "updated"; it never touches
/// `last_updated` itself, so anything that displays "this session last did
/// something at X" still gets the honest, un-widened answer — only the
/// active/idle *decision* uses the wider one. Only immediate children are
/// consulted: subagents can't themselves have subagents (`overview.md`
/// R10: no nesting beyond one level), so there's no deeper subtree to walk.
///
/// Separately, this also applies R6 (`command-center-ux.requirements.md`):
/// a top-level session with a `Running` child is displayed as `Running`
/// itself, regardless of window and regardless of what its own badge would
/// otherwise be — `NeedsYou`, `Blocked`, or a window-demoted `Idle`. This is
/// a different mechanism from the active-window widening above: that one
/// only decides whether a session stays in view; this one overrides the
/// badge a viewer actually reads. It keys on each child's own *displayed*
/// attention — i.e. after that child has itself gone through the window
/// demotion pass, not its raw pre-reclassification attention. A subagent
/// whose own last update fell outside the window (e.g. one that crashed
/// without ever getting a matching `Stop`) is no longer "actively running"
/// by the time this runs, and must not keep promoting its parent forever;
/// only a child still inside the window and still `Running` does. It's
/// skipped for a parent already `Running` (already correct, nothing to
/// override).
pub fn reclassify(
    sessions: Vec<SessionSnapshot>,
    now: Timestamp,
    window: Window,
) -> Vec<SessionSnapshot> {
    let demoted = match window {
        Window::All => sessions,
        Window::Minutes(w) => {
            let cutoff_ms = i64::from(w) * 60_000;

            let mut freshest_child: HashMap<SessionId, Timestamp> = HashMap::new();
            for s in &sessions {
                if let Some(parent) = &s.parent_id {
                    freshest_child
                        .entry(parent.clone())
                        .and_modify(|t| *t = (*t).max(s.last_updated))
                        .or_insert(s.last_updated);
                }
            }

            sessions
                .into_iter()
                .map(|mut s| {
                    let effective_updated = freshest_child
                        .get(&s.session_id)
                        .map(|child_freshest| s.last_updated.max(*child_freshest))
                        .unwrap_or(s.last_updated);
                    let age_ms = now.epoch_millis() - effective_updated.epoch_millis();
                    if age_ms > cutoff_ms {
                        s.attention = AttentionState::Idle {
                            last_update: s.last_updated,
                        };
                    }
                    s
                })
                .collect()
        }
    };

    let running_child_turn_started = earliest_running_child_turn_started(&demoted);

    demoted
        .into_iter()
        .map(|mut s| {
            if !matches!(s.attention, AttentionState::Running { .. }) {
                if let Some(turn_started) = running_child_turn_started.get(&s.session_id) {
                    s.attention = AttentionState::Running {
                        turn_started: *turn_started,
                    };
                }
            }
            s
        })
        .collect()
}

/// For each parent with at least one `Running` child (per `sessions`' own
/// attention, which callers pass in already window-demoted), the earliest
/// `turn_started` among those running children — the timestamp basis R6's
/// promoted parent badge carries. A parent with no running children has no
/// entry, so the promotion step leaves it untouched.
fn earliest_running_child_turn_started(
    sessions: &[SessionSnapshot],
) -> HashMap<SessionId, Timestamp> {
    let mut result: HashMap<SessionId, Timestamp> = HashMap::new();
    for s in sessions {
        let Some(parent) = &s.parent_id else {
            continue;
        };
        let AttentionState::Running { turn_started } = s.attention else {
            continue;
        };
        result
            .entry(parent.clone())
            .and_modify(|t| *t = (*t).min(turn_started))
            .or_insert(turn_started);
    }
    result
}

#[cfg(test)]
#[path = "reclassify_tests.rs"]
mod tests;
