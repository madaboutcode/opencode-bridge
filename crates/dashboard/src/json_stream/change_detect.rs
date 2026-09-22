//! R32-R39's change-detection engine for `agentgrid --json` (M2) — the
//! comparison that decides whether a newly built [`comparable::SnapshotCore`]
//! differs from the previously emitted one in a way T05's event loop must
//! emit (R33), using T03's comparable core so a purely sampled/derived-at-
//! emission-time field structurally cannot participate (R37, R39): there is
//! no such field on `SnapshotCore` to compare — see that module's own doc
//! comment.
//!
//! CONTRACT: json_stream::change_detect (requirements R32-R39)
//!
//! GUARANTEES:
//!   - [`should_emit`] decides emit-or-not by `SnapshotCore`'s derived
//!     `PartialEq` alone (R33) — no dirty flag, no hash, no manual
//!     field-by-field skip list.
//!   - [`should_emit`] never mutates or returns a sequence number (R38): it
//!     only answers emit-or-not. The caller (T05) owns the R13 `sequence`
//!     counter and increments it exactly on a `true` result.
//!   - [`WAKE_INTERVAL`] is the cadence T05's event loop wakes on to build a
//!     fresh core and re-check [`should_emit`] — see its own doc comment for
//!     the reasoning.
//!
//! EXPECTS:
//!   - Callers pass the previously *emitted* core, not merely the previously
//!     *built* one — `should_emit` has no memory of its own; a caller that
//!     rechecks against a core it never actually emitted will drift from
//!     what `sequence` claims was last sent.

use std::time::Duration;

use super::comparable::SnapshotCore;

/// T05's poll cadence for rebuilding a fresh `SnapshotCore` and re-checking
/// [`should_emit`] — a time-driven wake, not purely an event-driven one,
/// because R34 (a session crossing the active-window boundary) is a pure
/// function of the wall clock: no `SessionEvent` fires at the exact moment a
/// session's age crosses `W` minutes, so something has to poll for it.
///
/// 2 seconds: negligible latency against the smallest possible window
/// (`shell::window::MIN_MINUTES` = 1 minute = 60s) a boundary crossing could
/// occur in, while staying two orders of magnitude coarser than the TUI's
/// 250ms/50ms render tick (R36 — that tick alone must never drive emission)
/// and roughly three orders of magnitude finer than the 900s (15-minute)
/// default window the delivery profile discusses.
#[allow(dead_code)] // consumed by T05's event-loop wiring, not yet landed.
pub(crate) const WAKE_INTERVAL: Duration = Duration::from_secs(2);

/// Decides whether `next` must be emitted, given the previously *emitted*
/// core (`None` before the first emission — R32 always emits the initial
/// snapshot). Structural `PartialEq` on `SnapshotCore` is the entire rule
/// (R33): every field that can legitimately change what a consumer sees —
/// inventory membership, classification, layout grouping/ordering/names,
/// aggregate counts, health state, the active window itself — lives on
/// `SnapshotCore`; every field that can't (`sequence`, `emitted_at`, any
/// `*_age_secs`/`*_at`) does not exist on it at all (T03's `comparable.rs`,
/// R37/R39), so it structurally cannot cause a `true` result here.
#[allow(dead_code)] // consumed by T05's event-loop wiring, not yet landed.
pub(crate) fn should_emit(previous: Option<&SnapshotCore>, next: &SnapshotCore) -> bool {
    match previous {
        None => true,
        Some(prev) => prev != next,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::health::{ClaudeState, HealthSnapshot, OmpState, OpencodeState};
    use crate::json_stream::dto::SessionState;
    use crate::naming::{LiveSession, NamingClaimMap};
    use crate::shell::window::Window;
    use crate::snapshot::{
        AttentionState, HarnessKind, NeedsKind, ObservationStatus, ProjectId, SessionId,
        SessionSnapshot, Timestamp,
    };
    use std::path::PathBuf;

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
            observation: ObservationStatus::Current,
            parent_id: parent.map(|p| SessionId::new(harness, p)),
            attention,
            current_action: None,
            wire_title: None,
            model: None,
            usage: None,
            final_assistant_text: None,
            last_user_prompt: None,
            files_touched: Vec::new(),
            recent_actions: Vec::new(),
            created_at: Timestamp::from_epoch_millis(created_at_ms),
            last_updated: Timestamp::from_epoch_millis(last_updated_ms),
        }
    }

    fn naming_for(sessions: &[SessionSnapshot]) -> NamingClaimMap {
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

    fn health_snapshot(opencode: OpencodeState, claude: ClaudeState) -> HealthSnapshot {
        HealthSnapshot {
            opencode_state: opencode,
            claude_state: claude,
            omp_state: OmpState::Listening,
            frame_age: Some(Duration::from_secs(3)),
            claude_envelope_age: None,
        }
    }

    /// The steady-state health fixture most tests don't care about.
    fn hs() -> HealthSnapshot {
        health_snapshot(OpencodeState::SseLive, ClaudeState::Listening)
    }

    fn core(
        sessions: Vec<SessionSnapshot>,
        naming: &NamingClaimMap,
        window: Window,
        health: &HealthSnapshot,
        now: Timestamp,
    ) -> SnapshotCore {
        super::super::comparable::build_snapshot_core(
            sessions,
            naming,
            window,
            health,
            now,
            "0.1.0-test",
        )
    }

    #[test]
    fn no_previous_snapshot_always_emits() {
        let now = Timestamp::from_epoch_millis(1_000_000);
        let sessions = vec![session(
            OPENCODE,
            "a",
            "/tmp/proj",
            None,
            AttentionState::running_at(now),
            900_000,
            950_000,
        )];
        let naming = naming_for(&sessions);
        let next = core(sessions, &naming, Window::Minutes(15), &hs(), now);

        assert!(
            should_emit(None, &next),
            "the very first snapshot (no previously emitted core) must always emit"
        );
    }

    #[test]
    fn r33_inventory_membership_change_triggers_emit() {
        let now = Timestamp::from_epoch_millis(1_000_000);
        let base = vec![session(
            OPENCODE,
            "a",
            "/tmp/proj",
            None,
            AttentionState::running_at(now),
            900_000,
            950_000,
        )];
        let naming = naming_for(&base);
        let prev = core(base.clone(), &naming, Window::Minutes(15), &hs(), now);

        let mut with_second = base;
        with_second.push(session(
            OPENCODE,
            "b",
            "/tmp/proj",
            None,
            AttentionState::running_at(now),
            900_000,
            950_000,
        ));
        let naming2 = naming_for(&with_second);
        let next = core(with_second, &naming2, Window::Minutes(15), &hs(), now);

        assert!(
            should_emit(Some(&prev), &next),
            "a new session entering inventory must trigger emission"
        );
    }

    #[test]
    fn r33_classification_change_triggers_emit() {
        let now = Timestamp::from_epoch_millis(1_000_000);
        let running = vec![session(
            OPENCODE,
            "a",
            "/tmp/proj",
            None,
            AttentionState::running_at(now),
            900_000,
            950_000,
        )];
        let naming = naming_for(&running);
        let prev = core(running, &naming, Window::Minutes(15), &hs(), now);

        let idle = vec![session(
            OPENCODE,
            "a",
            "/tmp/proj",
            None,
            AttentionState::Idle {
                last_update: Timestamp::from_epoch_millis(950_000),
            },
            900_000,
            950_000,
        )];
        let naming2 = naming_for(&idle);
        let next = core(idle, &naming2, Window::Minutes(15), &hs(), now);

        assert_ne!(
            prev.inventory.sessions[0].classification, next.inventory.sessions[0].classification,
            "an attention transition must change the classification facet"
        );
        assert!(
            should_emit(Some(&prev), &next),
            "a session's classification change must trigger emission"
        );
    }

    #[test]
    fn r33_layout_ordering_change_triggers_emit() {
        let now = Timestamp::from_epoch_millis(1_000_000);
        let x = session(
            OPENCODE,
            "x",
            "/tmp/proj",
            None,
            AttentionState::running_at(now),
            900_000,
            950_000,
        );
        let y = session(
            OPENCODE,
            "y",
            "/tmp/proj",
            None,
            AttentionState::running_at(now),
            905_000,
            955_000,
        );

        let forward = vec![x.clone(), y.clone()];
        let naming_f = naming_for(&forward);
        let prev = core(forward, &naming_f, Window::Minutes(15), &hs(), now);

        let reversed = vec![y, x];
        let naming_r = naming_for(&reversed);
        let next = core(reversed, &naming_r, Window::Minutes(15), &hs(), now);

        let prev_ids: std::collections::HashSet<_> = prev.layout.projects[0]
            .sessions
            .iter()
            .map(|s| s.id.clone())
            .collect();
        let next_ids: std::collections::HashSet<_> = next.layout.projects[0]
            .sessions
            .iter()
            .map(|s| s.id.clone())
            .collect();
        assert_eq!(
            prev_ids, next_ids,
            "same two sessions must be present in both builds — only order differs"
        );
        assert_ne!(
            prev.layout.projects[0].sessions[0].id, next.layout.projects[0].sessions[0].id,
            "first-appearance order must actually flip between the two builds"
        );
        assert!(
            should_emit(Some(&prev), &next),
            "a layout ordering change must trigger emission"
        );
    }

    #[test]
    fn r33_aggregate_count_change_triggers_emit() {
        let now = Timestamp::from_epoch_millis(1_000_000);
        let with_needs_you = vec![
            session(
                OPENCODE,
                "a",
                "/tmp/proj",
                None,
                AttentionState::running_at(now),
                900_000,
                950_000,
            ),
            session(
                OPENCODE,
                "b",
                "/tmp/proj",
                None,
                AttentionState::running_at(now),
                900_000,
                950_000,
            ),
            session(
                CLAUDE,
                "c",
                "/tmp/proj",
                None,
                AttentionState::needs_you_at(
                    NeedsKind::Question,
                    Timestamp::from_epoch_millis(940_000),
                ),
                900_000,
                940_000,
            ),
        ];
        let naming1 = naming_for(&with_needs_you);
        let prev = core(with_needs_you, &naming1, Window::Minutes(15), &hs(), now);

        let all_settled = vec![
            session(
                OPENCODE,
                "a",
                "/tmp/proj",
                None,
                AttentionState::running_at(now),
                900_000,
                950_000,
            ),
            session(
                OPENCODE,
                "b",
                "/tmp/proj",
                None,
                AttentionState::running_at(now),
                900_000,
                950_000,
            ),
            session(
                CLAUDE,
                "c",
                "/tmp/proj",
                None,
                AttentionState::Idle {
                    last_update: Timestamp::from_epoch_millis(940_000),
                },
                900_000,
                940_000,
            ),
        ];
        let naming2 = naming_for(&all_settled);
        let next = core(all_settled, &naming2, Window::Minutes(15), &hs(), now);

        assert_ne!(
            prev.inventory.counts, next.inventory.counts,
            "needs_you resolving to idle must move the aggregate inventory buckets"
        );
        assert_ne!(
            prev.layout.counts, next.layout.counts,
            "the same resolution must move the aggregate layout buckets"
        );
        assert!(
            should_emit(Some(&prev), &next),
            "an aggregate count change must trigger emission"
        );
    }

    #[test]
    fn r33_health_status_change_triggers_emit() {
        let now = Timestamp::from_epoch_millis(1_000_000);
        let sessions = vec![session(
            OPENCODE,
            "a",
            "/tmp/proj",
            None,
            AttentionState::running_at(now),
            900_000,
            950_000,
        )];
        let naming = naming_for(&sessions);

        let prev = core(
            sessions.clone(),
            &naming,
            Window::Minutes(15),
            &health_snapshot(OpencodeState::SseLive, ClaudeState::Listening),
            now,
        );
        let next = core(
            sessions,
            &naming,
            Window::Minutes(15),
            &health_snapshot(OpencodeState::SseReconnecting, ClaudeState::Listening),
            now,
        );

        assert_ne!(prev.health, next.health);
        assert_eq!(
            prev.inventory, next.inventory,
            "a health-only change must not touch inventory"
        );
        assert_eq!(
            prev.layout, next.layout,
            "a health-only change must not touch layout"
        );
        assert!(
            should_emit(Some(&prev), &next),
            "a derived health-state change must trigger emission"
        );
    }

    #[test]
    fn r36_r37_age_only_churn_does_not_trigger_emit() {
        let sessions = vec![session(
            OPENCODE,
            "a",
            "/tmp/proj",
            None,
            AttentionState::running_at(Timestamp::from_epoch_millis(900_000)),
            900_000,
            950_000,
        )];
        let naming = naming_for(&sessions);

        let t0 = Timestamp::from_epoch_millis(1_000_000);
        // 5 seconds later — a TUI-redraw-scale gap (R36), well inside the
        // 15-minute window, nowhere near a boundary.
        let t1 = Timestamp::from_epoch_millis(1_005_000);

        let prev = core(sessions.clone(), &naming, Window::Minutes(15), &hs(), t0);
        let next = core(sessions, &naming, Window::Minutes(15), &hs(), t1);

        assert_eq!(
            prev, next,
            "sampled-age churn alone (R37) must not change the comparable core"
        );
        assert!(
            !should_emit(Some(&prev), &next),
            "no emission when only a sampled/age value would have differed"
        );
    }

    #[test]
    fn r39_emitted_at_and_age_fields_are_structurally_absent_from_comparison() {
        let sessions = vec![session(
            OPENCODE,
            "a",
            "/tmp/proj",
            None,
            AttentionState::running_at(Timestamp::from_epoch_millis(900_000)),
            900_000,
            950_000,
        )];
        let naming = naming_for(&sessions);

        // `Window::All` never reclassifies on elapsed time (`shell::
        // reclassify::reclassify`'s own doc comment), so even an hour's gap
        // between builds cannot move classification — isolating the claim
        // this test documents: `emitted_at`/`*_age_secs`/`*_at` do not exist
        // as fields on `SnapshotCore` at all, so no `now` gap, however
        // large, can make two otherwise-identical cores compare unequal.
        let t0 = Timestamp::from_epoch_millis(1_000_000);
        let t1 = Timestamp::from_epoch_millis(1_000_000 + 3_600_000);

        let prev = core(sessions.clone(), &naming, Window::All, &hs(), t0);
        let next = core(sessions, &naming, Window::All, &hs(), t1);

        assert_eq!(
            prev, next,
            "an hour's gap in `now` must not surface as a field difference on SnapshotCore"
        );
    }

    #[test]
    fn r34_session_crossing_window_boundary_triggers_emit() {
        let last_updated = Timestamp::from_epoch_millis(1_000_000);
        // T19 (`overview.md` R3.4) deliberately stopped `W` from age-demoting
        // a turn whose adapter still asserts current liveness, so the fixture
        // this emission claim is stated over is a session `W` still demotes —
        // a completed turn awaiting attention, not an open one.
        let sessions = vec![session(
            OPENCODE,
            "a",
            "/tmp/proj",
            None,
            AttentionState::needs_you_at(NeedsKind::Nudge, last_updated),
            900_000,
            1_000_000,
        )];
        let naming = naming_for(&sessions);

        // Same fixed window (15 minutes); only the wall clock moves. 5
        // minutes later the session is still inside the window; 20 minutes
        // later it has aged past the 15-minute cutoff.
        let inside_window = Timestamp::from_epoch_millis(1_000_000 + 5 * 60_000);
        let outside_window = Timestamp::from_epoch_millis(1_000_000 + 20 * 60_000);

        let prev = core(
            sessions.clone(),
            &naming,
            Window::Minutes(15),
            &hs(),
            inside_window,
        );
        let next = core(
            sessions,
            &naming,
            Window::Minutes(15),
            &hs(),
            outside_window,
        );

        assert_eq!(
            prev.window, next.window,
            "the window setting itself is unchanged — only the clock crossed the boundary"
        );
        assert_ne!(
            prev.inventory.sessions[0].classification, next.inventory.sessions[0].classification,
            "aging past the window cutoff must change the classification facet"
        );
        assert!(
            should_emit(Some(&prev), &next),
            "a session aging past the active-window cutoff must trigger emission"
        );
    }

    #[test]
    fn r47_window_demotion_agrees_between_inventory_and_layout_projections() {
        let now = Timestamp::from_epoch_millis(1_000_000);
        // Older than the 15-minute window: the finding's historical session.
        let old_activity = Timestamp::from_epoch_millis(1_000_000 - 16 * 60_000);
        // The positive control: a genuine wait inside the window.
        let recent_activity = Timestamp::from_epoch_millis(1_000_000 - 60_000);

        let sessions = vec![
            session(
                OPENCODE,
                "historical",
                "/tmp/proj",
                None,
                AttentionState::needs_you_at(NeedsKind::Nudge, old_activity),
                100,
                old_activity.epoch_millis(),
            ),
            session(
                OPENCODE,
                "recent",
                "/tmp/proj",
                None,
                AttentionState::needs_you_at(NeedsKind::Nudge, recent_activity),
                100,
                recent_activity.epoch_millis(),
            ),
            // A nested subagent child — the population the two projections
            // are allowed to disagree about (R28/R29). Deliberately a waiting
            // child, not a running one: `reclassify`'s R6 promotion raises a
            // parent with a running child to `Running`, which would mask the
            // parent's own badge this test is about.
            session(
                OPENCODE,
                "child",
                "/tmp/proj",
                Some("recent"),
                AttentionState::needs_you_at(NeedsKind::Nudge, recent_activity),
                100,
                recent_activity.epoch_millis(),
            ),
        ];
        let naming = naming_for(&sessions);
        let snapshot = core(sessions, &naming, Window::Minutes(15), &hs(), now);

        let inventory = |id: &str| {
            snapshot
                .inventory
                .sessions
                .iter()
                .find(|entry| entry.id == format!("opencode:{id}"))
                .unwrap_or_else(|| panic!("no inventory record for {id}"))
        };

        // R47, first half: truthful old age demotes to Idle and stops being
        // visible in the inventory projection — with no admission filter and
        // no second classifier, just the one window reclassification.
        let historical = inventory("historical");
        assert_eq!(historical.classification.state, SessionState::Idle);
        assert!(
            !historical.classification.visible,
            "a window-demoted historical session must not be visible"
        );
        assert_eq!(
            historical.last_activity_at, old_activity,
            "the record keeps the source activity time it was given"
        );
        assert_eq!(
            snapshot.inventory.counts.idle, 1,
            "the demoted record is still admitted and counted as Idle"
        );

        // R47, positive control: recent activity is untouched.
        let recent = inventory("recent");
        assert_eq!(recent.classification.state, SessionState::NeedsYou);
        assert!(recent.classification.visible);

        // The layout projection agrees on the demotion: the historical record
        // has no tiled row, and the project that survives carries only the
        // recent session (with its nested child).
        assert_eq!(snapshot.layout.projects.len(), 1);
        let project = &snapshot.layout.projects[0];
        assert_eq!(
            project
                .sessions
                .iter()
                .map(|s| s.id.as_str())
                .collect::<Vec<_>>(),
            vec!["opencode:recent"],
            "only the in-window session is rendered"
        );
        assert_eq!(project.sessions[0].state, SessionState::NeedsYou);
        assert_eq!(
            project.sessions[0].subagents.len(),
            1,
            "the nested child renders with its parent, not as a tiled row"
        );

        // Counts stay consistent under their distinct populations: the
        // inventory counts every discovered record (3, including the child),
        // the layout counts the top-level tiled population (2). The same
        // window definitions, different populations — never asserted equal.
        assert_eq!(snapshot.inventory.counts.sessions, 3);
        assert_eq!(snapshot.inventory.counts.needs_you, 2);
        assert_eq!(snapshot.inventory.counts.running, 0);
        assert_eq!(snapshot.layout.counts.sessions, 2);
        assert_eq!(snapshot.layout.counts.needs_you, 1);
        assert_eq!(snapshot.layout.counts.idle, 1);
        assert_eq!(snapshot.layout.counts.running, 0);
        assert_ne!(
            snapshot.inventory.counts.sessions, snapshot.layout.counts.sessions,
            "the nested child is counted by the inventory only"
        );
    }

    #[test]
    fn r35_window_value_change_triggers_emit() {
        let now = Timestamp::from_epoch_millis(10_000_000);
        // 20 minutes stale relative to `now` — outside a 15-minute window,
        // inside a 30-minute one.
        let last_updated = Timestamp::from_epoch_millis(10_000_000 - 20 * 60_000);
        // T19 (`overview.md` R3.4): an open turn with current liveness is no
        // longer age-demoted, so the window-width claim is stated over a
        // session `W` still demotes.
        let sessions = vec![session(
            OPENCODE,
            "a",
            "/tmp/proj",
            None,
            AttentionState::needs_you_at(NeedsKind::Nudge, last_updated),
            900_000,
            last_updated.epoch_millis(),
        )];
        let naming = naming_for(&sessions);

        let narrow = core(sessions.clone(), &naming, Window::Minutes(15), &hs(), now);
        let wide = core(sessions, &naming, Window::Minutes(30), &hs(), now);

        assert_ne!(narrow.window, wide.window);
        assert_ne!(
            narrow.inventory.sessions[0].classification, wide.inventory.sessions[0].classification,
            "the same 20-minute-stale session must classify differently under a 15m vs 30m window"
        );
        assert!(
            should_emit(Some(&narrow), &wide),
            "a window setting change must trigger emission"
        );
    }

    /// Documents `should_emit`'s return contract with T05: it only answers
    /// emit-or-not, never touches a counter itself — the caller increments
    /// `sequence` exactly once per `true` result, including skipping the
    /// repeated age-only rebuild that never changes the core.
    #[test]
    fn sequence_only_increments_on_emit_decision() {
        let now = Timestamp::from_epoch_millis(1_000_000);
        let running = vec![session(
            OPENCODE,
            "a",
            "/tmp/proj",
            None,
            AttentionState::running_at(now),
            900_000,
            950_000,
        )];
        let naming = naming_for(&running);

        let first_build = core(running.clone(), &naming, Window::Minutes(15), &hs(), now);
        // A re-poll moments later, same raw input — age-only churn, no real
        // change (mirrors r36_r37 above).
        let repoll_build = core(
            running.clone(),
            &naming,
            Window::Minutes(15),
            &hs(),
            Timestamp::from_epoch_millis(1_005_000),
        );
        let idle = vec![session(
            OPENCODE,
            "a",
            "/tmp/proj",
            None,
            AttentionState::Idle {
                last_update: Timestamp::from_epoch_millis(950_000),
            },
            900_000,
            950_000,
        )];
        let naming2 = naming_for(&idle);
        let changed_build = core(idle, &naming2, Window::Minutes(15), &hs(), now);

        let mut sequence = 0u64;
        let mut previous: Option<SnapshotCore> = None;
        for next in [first_build, repoll_build, changed_build] {
            if should_emit(previous.as_ref(), &next) {
                sequence += 1;
                previous = Some(next);
            }
        }

        assert_eq!(
            sequence, 2,
            "the counter must move exactly on the initial build and the real classification \
             change — never on the repeated age-only rebuild in between"
        );
    }
}
