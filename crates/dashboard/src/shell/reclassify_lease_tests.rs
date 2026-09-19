//! T01c (`tasks/2026-09-10-liveness-lease/contracts/T01c-attention-
//! honesty.md`): CLAUDE-SCN1, CLAUDE-SCN2, CLAUDE-T2, and CLAUDE-INV2's
//! display-reachable branches (per `spike-properties.md`), each proven
//! through the *real* `reclassify` path — a genuine [`SessionMachine`]
//! produces the published `AttentionState::Running` (with its real, private-
//! fielded `LivenessBasis`), which is then wrapped into a `SessionSnapshot`
//! and handed to [`reclassify`] itself, exactly as `shell::app::render`
//! does. This is deliberately not a call to `LivenessBasis::category`
//! directly with a hand-built basis — see `session_state::machine_tests`
//! for the machine-level property tests that already cover the underlying
//! judgment on its own; this file is the render-time counterpart the T01c
//! contract requires in addition to those.
//!
//! A separate file from `reclassify_tests.rs` (this module's existing `W`/R6
//! tests), mirroring T01b's own precedent (`session_state::
//! dismissal_regression_tests`, a new file for a distinct new behavior
//! class rather than folding into an existing one).
//!
//! `Category::Unknown` is deliberately not exercised here: it is
//! unreachable at the display layer by construction (the T01c contract's
//! "Unknown" section — no session is ever published before its first real
//! event, so no `Running` snapshot can ever carry a basis that decays into
//! `Unknown`). It stays covered only by `session_state::machine_tests::
//! claude_inv3_fresh_machine_reports_unknown_at_any_time`.

use std::path::PathBuf;
use std::time::Instant;

use super::reclassify;
use crate::session_state::events::Descriptor;
use crate::session_state::events::{
    CanonicalEvent, CanonicalEventKind, ContentObservation, DescriptorObservation, EventCause,
    ObservedField, ObservedTurn, ToolBehavior, ToolId, ToolOutcome, TurnOutcome,
};
use crate::session_state::machine::{
    Publication, SessionKey, SessionMachine, SessionProjection, MAX_LIFETIME_MILLIS,
};
use crate::shell::window::Window;
use crate::snapshot::{
    AttentionState, Category, HarnessKind, ObservationStatus, ProjectId, SessionId,
    SessionSnapshot, Timestamp,
};

fn ts(ms: i64) -> Timestamp {
    Timestamp::from_epoch_millis(ms)
}

fn key() -> SessionKey {
    SessionKey::new(1)
}

fn fresh_machine() -> SessionMachine {
    SessionMachine::new(
        key(),
        Descriptor::default(),
        ts(0),
        Some(MAX_LIFETIME_MILLIS),
    )
}

fn ev(kind: CanonicalEventKind, at: i64) -> CanonicalEvent {
    CanonicalEvent {
        target: key(),
        observed_at: ts(at),
        cause: EventCause::ExternalEvent,
        kind,
        turn_epoch: 0,
    }
}

fn observation(at: i64, kind: CanonicalEventKind) -> CanonicalEvent {
    CanonicalEvent {
        target: key(),
        observed_at: ts(at),
        cause: EventCause::ExternalObservation,
        kind,
        turn_epoch: 0,
    }
}

fn expect_snapshot(publication: Publication) -> SessionProjection {
    match publication {
        Publication::Snapshot(projection) => projection,
        other => panic!("expected Publication::Snapshot, got {other:?}"),
    }
}

fn ordinary_tool(id: &str) -> CanonicalEventKind {
    CanonicalEventKind::ToolStarted {
        id: ToolId::new(id),
        behavior: ToolBehavior::Ordinary,
        action: None,
        file: None,
    }
}

fn tool_finished(id: &str) -> CanonicalEventKind {
    CanonicalEventKind::ToolFinished {
        id: ToolId::new(id),
        outcome: ToolOutcome::Succeeded,
    }
}

fn turn_ended_ok() -> CanonicalEventKind {
    CanonicalEventKind::TurnEnded {
        outcome: Some(TurnOutcome::Succeeded),
        attention: None,
        text: None,
    }
}

fn no_op_observation(at: i64, turn: ObservedTurn) -> CanonicalEvent {
    observation(
        at,
        CanonicalEventKind::SessionObserved {
            source_updated_at: ts(at),
            descriptor: DescriptorObservation {
                wire_title: ObservedField::Keep,
            },
            turn,
            content: ContentObservation {
                last_user_prompt: ObservedField::Keep,
                final_assistant_text: ObservedField::Keep,
            },
        },
    )
}

/// Wraps a real [`SessionProjection`] (produced by a real [`SessionMachine`]
/// `apply()` call) into a [`SessionSnapshot`] the way an adapter's
/// publication shell would — the identity fields (`session_id`/`project_id`/
/// `parent_id`) are fixture-only, never read by anything this file asserts
/// on; `last_updated` is the caller's choice since it drives the *other*
/// (`W`-based) demotion, orthogonal to the one under test here.
fn snapshot_from(projection: SessionProjection, last_updated: Timestamp) -> SessionSnapshot {
    SessionSnapshot {
        session_id: SessionId::new(HarnessKind("test"), "s1"),
        project_id: ProjectId::from_canonical(PathBuf::from("/tmp/p")),
        observation: ObservationStatus::Current,
        parent_id: None,
        attention: projection.attention,
        current_action: projection.current_action,
        wire_title: projection.wire_title,
        model: projection.model,
        usage: projection.usage,
        final_assistant_text: projection.final_assistant_text,
        last_user_prompt: projection.last_user_prompt,
        files_touched: projection.files_touched,
        recent_actions: projection.recent_actions,
        created_at: projection.created_at,
        last_updated,
    }
}

/// CLAUDE-SCN1 through the real `reclassify` path: an orphaned open tool
/// with no matching close ages into a demoted `Stale` display purely by
/// elapsed time — reclassify is called at a later `now` with no new event
/// ever reaching `apply()` in between. (`tasks/2026-09-10-liveness-lease/
/// PLAN.md` follow-up supersedes the original Stale-renders-as-Idle
/// decision: residue with no honest close evidence now demotes to the
/// distinct `Stale` display, not `Idle`.)
#[test]
fn claude_scn1_orphaned_tool_demotes_to_stale_through_reclassify() {
    let mut m = fresh_machine();
    let now = Instant::now();
    m.apply(ev(CanonicalEventKind::TurnStarted, 0), now);
    let t = m.apply(ev(ordinary_tool("orphan"), 1), now);
    let projection = expect_snapshot(t.publication);
    assert!(
        matches!(projection.attention, AttentionState::Running { .. }),
        "sanity: must publish Running while genuinely fresh"
    );

    let snap = snapshot_from(projection, ts(1));
    let t_expired = ts(1 + MAX_LIFETIME_MILLIS + 1);
    let out = reclassify(vec![snap], t_expired, Window::All);
    assert!(
        matches!(out[0].attention, AttentionState::Stale { .. }),
        "an orphaned tool's expired lease must demote to Stale through the real reclassify path, \
         got {:?}",
        out[0].attention
    );
}

/// CLAUDE-SCN2 through the real `reclassify` path. Per `spike-properties.md`,
/// SCN2's actual claim has two parts: (1) the unmatched terminal (its opener
/// never arrives) ages purely by elapsed time — specifically the *still-open
/// turn from t=0* (the unmatched close itself leaves no residue; nothing
/// else in this scenario is ever closed before the healthy cycle below), and
/// (2) a *subsequent healthy turn* still reaches genuine `Idle` afterward,
/// unaffected by the earlier no-op. Part 1 is the piece a naive test can
/// skip by jumping straight to the healthy-turn resolution — this test
/// captures the intermediate expired-but-unresolved state and demotes it
/// through the real `reclassify` path before continuing to part 2.
#[test]
fn claude_scn2_unmatched_terminal_ages_to_stale_then_a_later_healthy_turn_still_reaches_idle() {
    let mut m = fresh_machine();
    let now = Instant::now();
    m.apply(ev(CanonicalEventKind::TurnStarted, 0), now);
    let t = m.apply(ev(tool_finished("race"), 1), now); // unmatched close: real no-op, no residue
    let projection = expect_snapshot(t.publication);
    assert!(
        matches!(projection.attention, AttentionState::Running { .. }),
        "sanity: the turn opened at t=0 is still open and fresh right after the no-op"
    );

    // Part 1: nothing closed the turn opened at t=0 (the unmatched terminal
    // was a pure no-op) -- it ages by elapsed time alone, through the real
    // reclassify path, before any subsequent turn ever starts. No honest
    // close evidence was ever produced, so this demotes to Stale, not Idle
    // (`tasks/2026-09-10-liveness-lease/PLAN.md` follow-up).
    let snap = snapshot_from(projection, ts(1));
    let t_expired = 1 + MAX_LIFETIME_MILLIS + 1;
    let out = reclassify(vec![snap], ts(t_expired), Window::All);
    assert!(
        matches!(out[0].attention, AttentionState::Stale { .. }),
        "the still-open t=0 turn (unaffected by the unmatched terminal no-op) must age to a \
         demoted Stale display through reclassify once its own lease expires, got {:?}",
        out[0].attention
    );

    // Part 2: a subsequent healthy turn/tool cycle still reaches a genuine
    // Idle at publish time, unaffected by the earlier no-op -- and that
    // already-honest Idle survives reclassify unchanged.
    m.apply(ev(CanonicalEventKind::TurnStarted, t_expired + 10), now);
    m.apply(ev(ordinary_tool("fresh2"), t_expired + 11), now);
    m.apply(ev(tool_finished("fresh2"), t_expired + 12), now);
    let t2 = m.apply(ev(turn_ended_ok(), t_expired + 13), now);
    let projection2 = expect_snapshot(t2.publication);
    assert!(
        matches!(projection2.attention, AttentionState::Idle { .. }),
        "sanity: the healthy cycle must already publish Idle honestly, not Running"
    );

    let snap2 = snapshot_from(projection2, ts(t_expired + 13));
    let out2 = reclassify(vec![snap2], ts(t_expired + 13), Window::All);
    assert!(
        matches!(out2[0].attention, AttentionState::Idle { .. }),
        "an already-honest Idle must survive reclassify unchanged"
    );
}

/// CLAUDE-T2 through the real `reclassify` path: an 8-hour real-time gap
/// with zero events reads `Stale` on "wake" once past `MAX_LIFETIME` (no
/// honest close evidence was ever produced — `tasks/2026-09-10-liveness-
/// lease/PLAN.md` follow-up), but the same session correctly stays
/// `Running` at any point *before* the gap exceeds the bound.
#[test]
fn claude_t2_wallclock_sleep_gap_through_reclassify() {
    let mut m = fresh_machine();
    let now = Instant::now();
    let t = m.apply(ev(CanonicalEventKind::TurnStarted, 0), now);
    let projection = expect_snapshot(t.publication);
    let snap = snapshot_from(projection, ts(0));

    let just_before_expiry = ts(MAX_LIFETIME_MILLIS - 1);
    let still_fresh = reclassify(vec![snap.clone()], just_before_expiry, Window::All);
    assert!(
        matches!(still_fresh[0].attention, AttentionState::Running { .. }),
        "must still read Running just before the bound"
    );

    let eight_hours_later = ts(8 * 3_600_000);
    let asleep = reclassify(vec![snap], eight_hours_later, Window::All);
    assert!(
        matches!(asleep[0].attention, AttentionState::Stale { .. }),
        "an 8-hour real-time gap must demote to Stale on wake through reclassify, got {:?}",
        asleep[0].attention
    );
}

/// CLAUDE-INV2's `Running`<->`Idle`-via-`idle_via_event` branch, reached
/// from a *real* published `Running` snapshot — not asserted at the machine
/// level alone. A turn closes with nothing blocking (`idle_via_event` set
/// true), then a REST observation reports the turn open again
/// (`ObservedTurn::OpenNow`, `apply_observed_turn`'s `FirstObservedOpen`
/// branch) *without* resetting `idle_via_event` — only `on_turn_started`/
/// `on_tool_started`'s genuine-new-open branches do that (see
/// `machine.rs`'s own KNOWN LIMITATIONS note on this exact gap) — so the
/// freshly published `Running`'s basis carries `idle_via_event=true`. Once
/// *that* basis's own lease later expires, `LivenessBasis::category` must
/// read `Idle`, not `Stale`.
#[test]
fn claude_inv2_running_to_idle_via_idle_via_event_is_reachable_through_reclassify() {
    let mut m = fresh_machine();
    let now = Instant::now();
    m.apply(ev(CanonicalEventKind::TurnStarted, 0), now);
    m.apply(ev(turn_ended_ok(), 5), now); // closes with nothing blocking -> idle_via_event=true

    let observed = m.apply(
        no_op_observation(
            10,
            ObservedTurn::OpenNow {
                observed_open_at: ts(10),
            },
        ),
        now,
    );
    let projection = expect_snapshot(observed.publication);
    let AttentionState::Running { liveness, .. } = projection.attention else {
        panic!(
            "expected Running immediately after the REST observation reopens the turn, got {:?}",
            projection.attention
        );
    };

    // Confirms the internal distinction directly through the one exposed
    // judgment function, then confirms it is now also render-reachable
    // (`tasks/2026-09-10-liveness-lease/PLAN.md` follow-up: Stale and Idle
    // render distinctly, so this is no longer only an internal distinction).
    let far_future = ts(10 + MAX_LIFETIME_MILLIS + 100);
    assert_eq!(
        liveness.category(far_future),
        Category::Idle,
        "idle_via_event must survive an ObservedTurn::OpenNow reopen and be read back once the \
         reopened basis's own lease expires -- Stale would mean idle_via_event was lost"
    );

    let snap = snapshot_from(projection, ts(10));
    let out = reclassify(vec![snap], far_future, Window::All);
    assert!(
        matches!(out[0].attention, AttentionState::Idle { .. }),
        "through the real reclassify path, the expired lease must demote to the honest Idle \
         display, not Stale -- got {:?}",
        out[0].attention
    );
}
