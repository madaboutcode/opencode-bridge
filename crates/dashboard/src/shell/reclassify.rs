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
//!
//! T01c (`tasks/2026-09-10-liveness-lease/contracts/T01c-attention-
//! honesty.md`) adds a second, independent time-derived demotion here,
//! lease-driven rather than `W`-driven: a `Running` session whose carried
//! [`crate::snapshot::LivenessBasis`] no longer reports `Category::Running`
//! at this frame's `now` is demoted — to [`AttentionState::Stale`] when the
//! lease expired with no honest close evidence (`Category::Stale`), to
//! `Idle` when it genuinely closed out (`Category::Idle`/`Category::
//! Unknown`). A `tasks/2026-09-10-liveness-lease/PLAN.md` follow-up
//! supersedes the original "Stale-renders-as-Idle" decision this module
//! first shipped with: Stale is now its own visible `mosaic::State`, not
//! folded into `Idle` — a session whose lease timeout is `None` (a trusted
//! transport) never reaches `Category::Stale` at all, so this demotion is
//! reachable only for a session admitted with a real `Some(millis)` bound.
//! Both demotions share the same pattern this module already proved safe
//! for `W` (R3.4): computed fresh every render frame from stored snapshots,
//! downstream of `shell::app`'s dismissal check, never written back to
//! `self.live` — so neither publishes anything and neither can un-dismiss a
//! tile. The lease demotion runs unconditionally (`Window::All` included —
//! the delivery profile's release bar governs *published* state, not this
//! render-time check), independently of the `W` demotion below, and
//! *before* it in this function so a lease-expired child doesn't get to
//! promote its parent via the R6 pass further down (mirrors how R6 already
//! keys off each child's own *post-`W`-demotion* attention, not its raw
//! one) — only a child still `AttentionState::Running` (never `Stale`) ever
//! promotes a parent.

use crate::shell::window::Window;
use std::collections::HashMap;

use crate::snapshot::{
    AttentionState, Category, LivenessBasis, ObservationStatus, SessionId, SessionSnapshot,
    Timestamp,
};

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
    let lease_checked: Vec<SessionSnapshot> = sessions
        .into_iter()
        .map(|mut s| {
            if s.observation == ObservationStatus::Unavailable {
                return s;
            }
            if let AttentionState::Running {
                turn_started,
                liveness,
                turn_start_is_exact,
            } = s.attention
            {
                match liveness.category(now) {
                    Category::Running => {}
                    // Residue past the lease with no honest close evidence —
                    // a distinct, visible display state (`AttentionState::
                    // Stale`'s own doc comment), not folded into `Idle`.
                    Category::Stale => {
                        s.attention = AttentionState::Stale {
                            turn_started,
                            liveness,
                            turn_start_is_exact,
                        };
                    }
                    // Honest event-evidenced idle, or nothing ever opened —
                    // both read as a genuine `Idle`.
                    Category::Idle | Category::Unknown => {
                        s.attention = AttentionState::Idle {
                            last_update: s.last_updated,
                        };
                    }
                }
            }
            s
        })
        .collect();

    let demoted = match window {
        Window::All => lease_checked,
        Window::Minutes(w) => {
            let cutoff_ms = i64::from(w) * 60_000;

            let mut freshest_child: HashMap<SessionId, Timestamp> = HashMap::new();
            for s in &lease_checked {
                if let Some(parent) = &s.parent_id {
                    freshest_child
                        .entry(parent.clone())
                        .and_modify(|t| *t = (*t).max(s.last_updated))
                        .or_insert(s.last_updated);
                }
            }

            lease_checked
                .into_iter()
                .map(|mut s| {
                    if s.observation == ObservationStatus::Unavailable {
                        return s;
                    }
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
            if s.observation == ObservationStatus::Unavailable {
                return s;
            }
            if !matches!(s.attention, AttentionState::Running { .. }) {
                if let Some((turn_started, liveness, turn_start_is_exact)) =
                    running_child_turn_started.get(&s.session_id)
                {
                    s.attention = AttentionState::Running {
                        turn_started: *turn_started,
                        liveness: *liveness,
                        turn_start_is_exact: *turn_start_is_exact,
                    };
                }
            }
            s
        })
        .collect()
}

/// For each parent with at least one `Running` child (per `sessions`' own
/// attention, which callers pass in already lease- and window-demoted), the
/// earliest `turn_started` among those running children plus that same
/// child's own carried `liveness` — the basis R6's promoted parent badge
/// carries (its `liveness` is never read, only carried onward opaquely, so
/// the promoted parent's own badge is itself subject to the same lease check
/// on a later frame). A parent with no running children has no entry, so the
/// promotion step leaves it untouched.
fn earliest_running_child_turn_started(
    sessions: &[SessionSnapshot],
) -> HashMap<SessionId, (Timestamp, LivenessBasis, bool)> {
    let mut result: HashMap<SessionId, (Timestamp, LivenessBasis, bool)> = HashMap::new();
    for s in sessions {
        let Some(parent) = &s.parent_id else {
            continue;
        };
        if s.observation == ObservationStatus::Unavailable {
            continue;
        }
        let AttentionState::Running {
            turn_started,
            liveness,
            turn_start_is_exact,
        } = s.attention
        else {
            continue;
        };
        result
            .entry(parent.clone())
            .and_modify(|(t, l, e)| {
                if turn_started < *t {
                    *t = turn_started;
                    *l = liveness;
                    *e = turn_start_is_exact;
                }
            })
            .or_insert((turn_started, liveness, turn_start_is_exact));
    }
    result
}

#[cfg(test)]
#[path = "reclassify_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "reclassify_lease_tests.rs"]
mod lease_tests;
