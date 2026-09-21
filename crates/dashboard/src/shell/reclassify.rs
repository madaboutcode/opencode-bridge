//! R3/R3.1's active-window reclassification (`docs/specs/dashboard/
//! overview.md` R3) — deliberately *not* T09's job. `snapshot.rs`'s own doc
//! comment on `AttentionState::Idle` says so directly: adapters may construct
//! `Idle` (Claude does so when it has no turn facts), while the active-window `W`
//! is a core/T12-owned, keyboard-adjustable setting the adapter has no
//! visibility into. This module is that core-side computation: it turns a
//! stale `Running`/`NeedsYou` session into `Idle`, based on
//! `SessionSnapshot::last_updated` — never `attention`'s own timestamp
//! basis (turn-start/turn-end). Adapters populate that field from their
//! authoritative source activity, or — for a harness that cannot report
//! completion on its own channel — an eligible synthetic heartbeat.
//!
//! T19 (`tasks/2026-09-19-invariant-rebuild-completion/contracts/
//! T19-opencode-heartbeat-removal.md`, `overview.md` R3.4): the `W` arm
//! defers age-demotion only while an open turn is **currently attested**.
//! Both the `Running` badge and the `NeedsYou` badge a human wait masks carry
//! the same [`LivenessBasis`] (`snapshot.rs`'s `AttentionState` doc states the
//! invariant they must uphold), and a basis still reading
//! [`Category::Running`] at this frame's `now` says the adapter's liveness
//! judgment still vouches for it. That is the whole reason the OpenCode
//! adapter no longer needs a synthetic 30-second republish to keep such a turn
//! on screen.
//!
//! v3 adds the bound: the basis also names *how* the turn is attested
//! ([`OpenAuthority`]). An event-attested turn on a loss-detecting channel is
//! a standing assertion, so the adapter's own liveness judgment bounds it and
//! `W` does not override it. A turn only ever *observed* open is the reading
//! and nothing more, so it is current while its own evidence is inside `W` —
//! past that its open claim is retired — and, from T21, the session is then
//! the **`Idle`** state: hidden and counted idle, never `Unknown` and never
//! still asserted current. A closed-verdict `NeedsYou` carries a
//! basis that vouches for nothing open, so it ages out exactly as before: this
//! rule never keeps a historical badge current. Like every other pass in this
//! module it is a projection-time judgment only — no publication, no freshness
//! write, displayed age still advancing truthfully — and nothing else exempts
//! a session from `W`.
//!
//! T21 (`tasks/2026-09-19-invariant-rebuild-completion/contracts/
//! T21-stale-unknown-becomes-idle.md`) bounds the visible `Unknown` state
//! itself. The delivery profile's approved amendment is the spec: when the
//! current turn cannot be attested, inside `W` the session stays visibly
//! `Unknown` so a freshly submitted prompt or a transient observation failure
//! does not disappear while truth is being established; outside `W` that
//! stale unattested observation is effectively `Idle` — hidden and counted
//! idle, in the TUI layout/counts and in every JSON projection. It is an
//! uncertainty policy, not a claim that the harness reported the turn closed,
//! and it accepts a named false-negative risk: an unattested session that is
//! genuinely active past `W` is demoted and hidden (reversal trigger stated in
//! the profile). Bounded here means: every `Idle` decision in this pass uses
//! R3.3's effective last update — the newer of a session's own activity and
//! its freshest child's — so a live child still keeps its parent visible, and
//! every `Unavailable` this function returns is inside `W` on that same basis.
//! Event-attested liveness (T19 Rule 1) and a live `NeedsYou` wait are
//! untouched: only unattested or stale-attested material moves.
//!
//! v4 adds Rule 3 to the same stage that promotes a parent whose child is
//! `Running` (R6): that stage now consumes each child's post-attestation
//! effective classification. Only a currently, truthfully `Running` child
//! promotes `Running`; a child whose assertion is uncertain rolls up at most
//! the visible unknown state, and only where the parent has no current
//! attention of its own to protect. Aggregation may preserve or weaken a
//! child's certainty, never strengthen `Unknown` into `Running`.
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
    AttentionState, Category, LivenessBasis, ObservationStatus, OpenAuthority, SessionId,
    SessionSnapshot, Timestamp,
};

/// Reclassifies `sessions` for this frame's render call. Under
/// `Window::All` (R8's `a`), every session counts as active regardless of
/// age — nothing is reclassified. Under `Window::Minutes(w)`, a session
/// becomes `Idle` when its *effective* last-updated time is more than `w`
/// minutes older than `now`; everything else (including a session already
/// inside the window) is returned unchanged. Two classes are decided through
/// the attention's carried `LivenessBasis` instead of by age: a session whose
/// basis still categorizes its open turn live is kept when that liveness is
/// event-attested (the adapter's own judgment bounds it) or when an observed
/// assertion's evidence is still inside `W`; an observed assertion whose
/// evidence has aged out is retired — outside `W` the session is then `Idle`
/// (hidden, counted idle, T21), and inside it only because a live child keeps
/// it there it is the visible `Unknown` state (T19 v3 Rules 1-2; see the
/// module doc).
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
/// attention — i.e. after that child has itself gone through the lease and
/// window passes, not its raw pre-reclassification attention. A subagent
/// whose own last update fell outside the window (e.g. one that crashed
/// without ever getting a matching `Stop`) is no longer "actively running"
/// by the time this runs, and must not keep promoting its parent forever;
/// only a child still inside the window and still `Running` does. It's
/// skipped for a parent already `Running` (already correct, nothing to
/// override).
///
/// T19 v4 Rule 3 (`T19-opencode-heartbeat-removal.md`) makes that rollup
/// consume each child's **post-attestation effective classification** rather
/// than its structural turn, because a child's open turn may itself be an
/// expired observation: a parent is promoted to `Running` only from a child
/// that is currently and truthfully `Running`; a child whose assertion is
/// uncertain rolls up **at most uncertainty**, so a parent with no truthful
/// `Running` child inherits the visible unknown state instead of a
/// `Running` it cannot support; and that uncertainty is never allowed to
/// overwrite a parent's own current attention (its `Running`, its `NeedsYou`
/// verdict, or its lease-derived `Stale`) — only its non-current `Idle`. The
/// invariant is monotonic evidence: aggregation may preserve or weaken a
/// child's certainty, never strengthen `Unknown` into `Running`.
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
            // `W` in milliseconds. Two boundary conventions meet here, both
            // deliberate: the ordinary age demotion below keeps R3.2's
            // historical "more than `W` minutes old" reading (a session
            // exactly `W` old is still active — `exactly_at_the_boundary_is_
            // still_active_not_idle`), while the uncertainty bound this task
            // adds is *strict*: a reading taken exactly `W` ago has already
            // outlived its own evidence, so `Unknown` renders strictly inside
            // `W` and everything at or past it is `Idle`
            // (`T21-stale-unknown-becomes-idle.md`, acceptance 2).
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
                    // R3.3's effective last update, the basis of *every* `Idle`
                    // decision below: the newer of this session's own activity
                    // and its freshest child's, so a live subagent keeps its
                    // parent on screen.
                    let effective_updated = freshest_child
                        .get(&s.session_id)
                        .map(|child_freshest| s.last_updated.max(*child_freshest))
                        .unwrap_or(s.last_updated);
                    let age_ms = now.epoch_millis() - effective_updated.epoch_millis();

                    // T21 (`T21-stale-unknown-becomes-idle.md`): the visible
                    // unknown state is bounded by `W`. A session whose turn
                    // the adapter could not establish is `Unknown` only while
                    // its evidence is inside `W` (a just-submitted prompt
                    // whose turn has not registered, or a transient
                    // observation failure); outside it, that stale unattested
                    // observation is `Idle` — hidden, counted idle, on every
                    // projection. This is an uncertainty policy, never a claim
                    // that the harness reported the turn closed.
                    if s.observation == ObservationStatus::Unavailable {
                        if age_ms >= cutoff_ms {
                            close_stale_unknown(&mut s);
                        }
                        return s;
                    }
                    // T19 v3 (`T19-opencode-heartbeat-removal.md` Rule 2):
                    // the exemption applies only while the open assertion is
                    // *currently* attested. The basis names its authority —
                    // an event-attested turn is a standing assertion bounded
                    // by the adapter's own liveness judgment (`category`,
                    // which `W` may not second-guess), while a point-in-time
                    // source reading is the whole claim and is therefore
                    // current only while its own evidence is inside `W`.
                    // This is a projection-time judgment only — no
                    // publication, no freshness write, `activity_revision`
                    // untouched. `Stale`/`Idle` carry no live claim (`Stale`
                    // is this pipeline's own demotion result), and a
                    // closed-verdict `NeedsYou`'s basis vouches for nothing
                    // open, so both still age out below.
                    let open_authority = match &s.attention {
                        AttentionState::Running { liveness, .. }
                        | AttentionState::NeedsYou { liveness, .. } => {
                            if liveness.category(now) == Category::Running {
                                liveness.open_authority()
                            } else {
                                None
                            }
                        }
                        AttentionState::Stale { .. } | AttentionState::Idle { .. } => None,
                    };
                    match open_authority {
                        Some(OpenAuthority::EventAttested) => return s,
                        Some(OpenAuthority::Observed)
                            if now.epoch_millis() - s.last_updated.epoch_millis() < cutoff_ms =>
                        {
                            return s;
                        }
                        Some(OpenAuthority::Observed) => {
                            // The reading outlived its own evidence and no
                            // newer attestation arrived, so the turn cannot be
                            // claimed current any more — but nothing says it
                            // ended either. T21: outside `W` the honest
                            // effective state for a stale unattested
                            // observation is `Idle`, the same result every
                            // other aged-out session gets; inside `W` on this
                            // session's effective age (a live child, R3.3)
                            // the session stays on screen, and what it stays
                            // on screen as is T19 v3's visible unknown state.
                            // Both are projections of one judgment, decided
                            // here once.
                            if age_ms >= cutoff_ms {
                                close_stale_unknown(&mut s);
                            } else {
                                s.observation = ObservationStatus::Unavailable;
                            }
                            return s;
                        }
                        None => {}
                    }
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

    let child_rollup = child_rollup(&demoted);

    demoted
        .into_iter()
        .map(|mut s| {
            // A session that is already the visible unknown state stays
            // exactly as it is. T21 needs no second bound here: the only
            // uncertainty a rollup can inherit comes from a child still
            // carrying it, and a child carries it only while its own evidence
            // is inside `W` — which, through R3.3's effective-last-update
            // basis, bounds this parent's age inside `W` too. Every
            // `Unavailable` this function returns is therefore inside `W`,
            // which is exactly the rule the W arm enforces above.
            if s.observation == ObservationStatus::Unavailable {
                return s;
            }
            let Some(rollup) = child_rollup.get(&s.session_id) else {
                return s;
            };
            match rollup {
                ChildRollup::Running {
                    turn_started,
                    liveness,
                    turn_start_is_exact,
                } => {
                    if !matches!(s.attention, AttentionState::Running { .. }) {
                        s.attention = AttentionState::Running {
                            turn_started: *turn_started,
                            liveness: *liveness,
                            turn_start_is_exact: *turn_start_is_exact,
                        };
                    }
                    s
                }
                ChildRollup::Unknown => {
                    // T19 v4 Rule 3: uncertainty rolls up as uncertainty, and
                    // only where the parent has no current attention of its
                    // own to protect. `Idle` is the one state that is not a
                    // current claim about this session (it is a demotion
                    // result), so it is the only one an uncertain child may
                    // replace — `Running`/`NeedsYou`/`Stale` are the parent's
                    // own evidence or its own badge, and a child's uncertainty
                    // may never overwrite them.
                    if matches!(s.attention, AttentionState::Idle { .. }) {
                        s.observation = ObservationStatus::Unavailable;
                    }
                    s
                }
            }
        })
        .collect()
}

/// T21's one bound on the visible unknown state: an unattested observation is
/// `Unknown` only inside `W`, so past it the classifier emits the ordinary
/// demotion every consumer already understands — the observation marker is
/// cleared and the badge becomes `Idle`, which hides the tile from the layout
/// and counts the record idle.
///
/// This is the classifier's *effective* answer, not a claim about what the
/// adapter observed: `observation` is part of the pair the projections read,
/// so clearing it is how "effectively `Idle`" is expressed without any
/// consumer needing a second rule. It is a projection-time judgment like every
/// other pass here — nothing is published, no freshness is written, and the
/// displayed age still advances truthfully.
fn close_stale_unknown(s: &mut SessionSnapshot) {
    s.observation = ObservationStatus::Current;
    s.attention = AttentionState::Idle {
        last_update: s.last_updated,
    };
}

/// What one child may contribute to its parent's badge (T19 v4 Rule 3),
/// decided from the child's **post-attestation effective classification** —
/// its state as the passes above have already left it, never its raw
/// structural turn.
#[derive(Clone, Copy)]
enum ChildRollup {
    /// The child is currently and truthfully `Running`: its own display basis
    /// is what a parent may inherit.
    Running {
        turn_started: Timestamp,
        liveness: LivenessBasis,
        turn_start_is_exact: bool,
    },
    /// The child's open assertion is uncertain — expired to the visible
    /// unknown state, or never established. At most this certainty may roll
    /// up; it may never be upgraded at the parent.
    Unknown,
}

impl ChildRollup {
    /// Aggregation may preserve or weaken a child's certainty, never
    /// strengthen it: a truthfully `Running` child beats an uncertain one, and
    /// among `Running` children the earliest turn start is carried (R6's
    /// existing rule, unchanged).
    fn merge(self, other: Self) -> Self {
        match (self, other) {
            (
                ChildRollup::Running {
                    turn_started: mine, ..
                },
                ChildRollup::Running {
                    turn_started: theirs,
                    ..
                },
            ) => {
                if theirs < mine {
                    other
                } else {
                    self
                }
            }
            (ChildRollup::Running { .. }, ChildRollup::Unknown) => self,
            (ChildRollup::Unknown, ChildRollup::Running { .. }) => other,
            (ChildRollup::Unknown, ChildRollup::Unknown) => ChildRollup::Unknown,
        }
    }
}

/// For each parent with at least one child that contributes something, what
/// that parent may inherit — the child whose effective classification is
/// `Running` (its own carried basis, forwarded opaquely: its `liveness` is
/// never read here, only carried onward, so an inherited badge is subject to
/// the same checks as the child's own on any later frame), or the fact that a
/// child is uncertain. A closed or `Idle` child contributes nothing at all.
fn child_rollup(sessions: &[SessionSnapshot]) -> HashMap<SessionId, ChildRollup> {
    let mut result: HashMap<SessionId, ChildRollup> = HashMap::new();
    for s in sessions {
        let Some(parent) = &s.parent_id else {
            continue;
        };
        let child = match (&s.observation, &s.attention) {
            // `Unavailable` takes precedence over the retained attention: an
            // expired or unestablished observation is uncertain whatever the
            // badge underneath still says.
            (ObservationStatus::Unavailable, _) => ChildRollup::Unknown,
            (
                ObservationStatus::Current,
                AttentionState::Running {
                    turn_started,
                    liveness,
                    turn_start_is_exact,
                },
            ) => ChildRollup::Running {
                turn_started: *turn_started,
                liveness: *liveness,
                turn_start_is_exact: *turn_start_is_exact,
            },
            // A closed, waiting, stale or idle child promotes nothing.
            _ => continue,
        };
        result
            .entry(parent.clone())
            .and_modify(|existing| *existing = existing.merge(child))
            .or_insert(child);
    }
    result
}

#[cfg(test)]
#[path = "reclassify_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "reclassify_lease_tests.rs"]
mod lease_tests;
