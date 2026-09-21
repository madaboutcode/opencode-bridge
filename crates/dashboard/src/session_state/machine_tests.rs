//! Reducer tests — design §11.2. Every required scenario from that section
//! has a test here (see each test's doc comment for which scenario it
//! covers); a few scenarios are split across more than one `#[test]` for
//! "one test, one thing" clarity.

use std::time::{Duration, Instant};

use super::*;
use crate::snapshot::{AttentionState, NeedsKind, ObservationStatus, Timestamp, Usage};

fn key() -> SessionKey {
    SessionKey::new(1)
}

fn ts(ms: i64) -> Timestamp {
    Timestamp::from_epoch_millis(ms)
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
    ev_epoch(kind, at, 0)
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

/// Invariant 2 (T05): same as [`ev`], with an explicit `turn_epoch` for
/// tests that exercise `apply`'s epoch rejection directly.
fn ev_epoch(kind: CanonicalEventKind, at: i64, turn_epoch: u64) -> CanonicalEvent {
    CanonicalEvent {
        target: key(),
        observed_at: ts(at),
        cause: EventCause::ExternalEvent,
        kind,
        turn_epoch,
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

/// Test-only accessor for the open tools inside `Phase::Running` —
/// containment (`tasks/2026-09-14-invariant-rebuild/design.md`) means
/// `open_tools` no longer lives directly on `SessionState`. Panics if the
/// session is `Idle`, since tests reaching for this are asserting facts
/// about tools that can only exist while Running.
fn open_tools(m: &SessionMachine) -> &HashMap<ToolId, OpenTool> {
    match &m.state.phase {
        Phase::Running { open_tools, .. } => open_tools,
        Phase::Idle { .. } => panic!("expected Phase::Running, session is Idle"),
    }
}

/// Test-only accessor for `Phase::Running`'s `last_activity_at` lease basis
/// — see [`open_tools`]'s doc comment for why this moved off `SessionState`.
fn last_activity_at(m: &SessionMachine) -> Timestamp {
    match &m.state.phase {
        Phase::Running {
            last_activity_at, ..
        } => *last_activity_at,
        Phase::Idle { .. } => panic!("expected Phase::Running, session is Idle"),
    }
}

/// Test-only accessor for `Phase::Idle`'s verdict — the turn's terminal
/// attention, contained inside the phase by construction.
fn verdict(m: &SessionMachine) -> Option<(NeedsKind, Timestamp)> {
    match m.state.phase {
        Phase::Idle { verdict } => verdict,
        Phase::Running { .. } => None,
    }
}

#[test]
fn unavailable_observation_is_visible_until_current_turn_evidence_arrives() {
    let mut machine = fresh_machine();
    let now = Instant::now();

    machine.apply(ev(CanonicalEventKind::TurnStarted, 0), now);
    let unknown = machine.apply(
        observation(
            1,
            CanonicalEventKind::SessionObservationUnavailable {
                source_updated_at: None,
            },
        ),
        now,
    );
    let unknown_projection = expect_snapshot(unknown.publication);
    assert_eq!(
        unknown_projection.observation,
        ObservationStatus::Unavailable
    );
    assert!(matches!(
        unknown_projection.attention,
        AttentionState::Running { .. }
    ));

    let metadata = machine.apply(
        ev(
            CanonicalEventKind::SessionMetadataUpdated {
                source_updated_at: None,
                title: ObservedField::Keep,
                model: ObservedField::Keep,
                usage: ObservedField::Keep,
            },
            2,
        ),
        now,
    );
    let metadata_projection = expect_snapshot(metadata.publication);
    assert_eq!(
        metadata_projection.observation,
        ObservationStatus::Unavailable
    );
    let permission = machine.apply(
        ev(
            CanonicalEventKind::HumanAttentionRequested {
                kind: NeedsKind::Permission,
                related_tool: None,
                text: None,
                detail: AttentionDetail::Fallback,
            },
            2,
        ),
        now,
    );
    let permission_projection = expect_snapshot(permission.publication);
    assert_eq!(
        permission_projection.observation,
        ObservationStatus::Unavailable
    );

    let closed = machine.apply(
        ev(
            CanonicalEventKind::TurnEnded {
                outcome: Some(TurnOutcome::Succeeded),
                attention: None,
                text: None,
            },
            3,
        ),
        now,
    );
    let closed_projection = expect_snapshot(closed.publication);
    assert_eq!(closed_projection.observation, ObservationStatus::Current);
    assert!(matches!(
        closed_projection.attention,
        AttentionState::Idle { .. }
    ));
}

/// T18 acceptance 3 (`SessionObservationUnavailable`'s two sub-cases, tracked
/// route). The event's freshness basis is exactly what its own REST response
/// evidenced: a session response that *did* arrive supplies its
/// `time.updated`, and a response that never arrived supplies nothing —
/// `observed_at` is the receipt of either one, and is never activity.
#[test]
fn unavailable_observation_advances_freshness_only_when_its_response_evidenced_a_time() {
    let now = Instant::now();
    let far_future = MAX_LIFETIME_MILLIS + 1000;

    // (i) `info` itself unavailable: no source activity time exists, so the
    // session's freshness must not move at all. The receipt cannot stand in.
    let mut m = fresh_machine();
    m.apply(ev(CanonicalEventKind::TurnStarted, 0), now);
    let absent = m.apply(
        observation(
            far_future,
            CanonicalEventKind::SessionObservationUnavailable {
                source_updated_at: None,
            },
        ),
        now,
    );
    let absent_projection = expect_snapshot(absent.publication);
    assert_eq!(
        absent_projection.observation,
        ObservationStatus::Unavailable,
        "the tracked route still follows T13c's explicit unknown policy"
    );
    assert_eq!(
        absent_projection.freshness_at,
        ts(0),
        "a failure's receipt time must never become the session's activity time"
    );
    assert_eq!(
        last_activity_at(&m),
        ts(far_future),
        "the liveness lease still reads the envelope's receipt instant — \
         observed_at keeps its own meaning"
    );

    // (ii) `info` present, its dependent message fetch failed: the response's
    // own activity time is real and must be used, not the receipt.
    let mut m = fresh_machine();
    m.apply(ev(CanonicalEventKind::TurnStarted, 0), now);
    let evidenced = m.apply(
        observation(
            999,
            CanonicalEventKind::SessionObservationUnavailable {
                source_updated_at: Some(ts(10)),
            },
        ),
        now,
    );
    assert_eq!(
        expect_snapshot(evidenced.publication).freshness_at,
        ts(10),
        "the session response's own time.updated is the activity time, not receipt 999"
    );
}

/// Scenario 1: parallel tools a/b — terminal a leaves b open and Running.
/// Containment (`tasks/2026-09-14-invariant-rebuild/design.md`) changes the
/// second half: a whole-turn terminal now drops every open tool by
/// construction (not just "closes neither"), so b's own terminal afterward
/// is a no-op — b was already gone.
#[test]
fn parallel_tools_independent_terminal_leaves_the_other_open_whole_turn_terminal_drops_both() {
    let mut m = fresh_machine();
    let now = Instant::now();
    let a = ToolId::new("a");
    let b = ToolId::new("b");

    m.apply(ev(CanonicalEventKind::TurnStarted, 0), now);
    m.apply(ev(ordinary_tool("a"), 1), now);
    m.apply(ev(ordinary_tool("b"), 2), now);

    let t1 = m.apply(
        ev(
            CanonicalEventKind::ToolFinished {
                id: a,
                outcome: ToolOutcome::Succeeded,
            },
            3,
        ),
        now,
    );
    assert!(t1.semantic_change);
    let p1 = expect_snapshot(t1.publication);
    assert!(
        matches!(p1.attention, AttentionState::Running { .. }),
        "b is still open"
    );

    let t2 = m.apply(
        ev(
            CanonicalEventKind::TurnEnded {
                outcome: Some(TurnOutcome::Succeeded),
                attention: None,
                text: None,
            },
            4,
        ),
        now,
    );
    let p2 = expect_snapshot(t2.publication);
    assert!(
        matches!(p2.attention, AttentionState::Idle { .. }),
        "containment: a whole-turn terminal drops every open tool (including b) by construction"
    );

    // b was already dropped by TurnEnded above -- its own terminal is now a
    // semantic no-op (unknown id in Idle), and the session stays Idle.
    let t3 = m.apply(
        ev(
            CanonicalEventKind::ToolFinished {
                id: b,
                outcome: ToolOutcome::Succeeded,
            },
            5,
        ),
        now,
    );
    assert!(
        !t3.semantic_change,
        "b is already gone -- an unknown id in Idle is a no-op"
    );
    let p3 = expect_snapshot(t3.publication);
    assert!(matches!(p3.attention, AttentionState::Idle { .. }));
}

/// Scenario 2: a human tool creates one open tool plus one wait and
/// projects NeedsYou.
#[test]
fn human_tool_start_creates_open_tool_and_wait_and_projects_needs_you() {
    let mut m = fresh_machine();
    let now = Instant::now();
    let id = ToolId::new("q1");

    m.apply(ev(CanonicalEventKind::TurnStarted, 0), now);
    let t = m.apply(
        ev(
            CanonicalEventKind::ToolStarted {
                id,
                behavior: ToolBehavior::RequiresHumanInput(NeedsKind::Question),
                action: Some("asking: pick a file".to_string()),
                file: None,
            },
            1,
        ),
        now,
    );

    assert_eq!(t.diagnostic, None);
    let p = expect_snapshot(t.publication);
    assert!(matches!(
        p.attention,
        AttentionState::NeedsYou {
            kind: NeedsKind::Question,
            ..
        }
    ));
    assert_eq!(p.current_action.as_deref(), Some("asking: pick a file"));
}

/// Scenario 3: an uncorrelated attention request alone sets no heartbeat
/// eligibility; a separate open lifecycle still does.
#[test]
fn uncorrelated_wait_alone_has_no_heartbeat_but_a_separate_open_lifecycle_does() {
    let mut m = fresh_machine();
    let now = Instant::now();

    m.apply(
        ev(
            CanonicalEventKind::HumanAttentionRequested {
                kind: NeedsKind::Nudge,
                related_tool: None,
                text: None,
                detail: AttentionDetail::Primary,
            },
            0,
        ),
        now,
    );
    assert_eq!(
        m.next_heartbeat_due(),
        None,
        "an uncorrelated wait alone must not create heartbeat eligibility"
    );

    m.apply(ev(CanonicalEventKind::TurnStarted, 1), now);
    assert_eq!(
        m.next_heartbeat_due(),
        Some(now + HEARTBEAT_INTERVAL),
        "the separately open turn must still set a heartbeat lease"
    );
}

/// Scenario 4a: TurnStarted retires an uncorrelated wait from a prior
/// lifecycle. Containment (`tasks/2026-09-14-invariant-rebuild/design.md`
/// D5) changes why the result is still `Running`: a second `TurnStarted`
/// replaces the entire `Running` variant, dropping tool x along with it —
/// the projected `Running` here reflects the *new* turn being open, not x
/// surviving.
#[test]
fn turn_started_retires_uncorrelated_wait_and_replaces_running_dropping_prior_tools() {
    let mut m = fresh_machine();
    let now = Instant::now();

    m.apply(ev(CanonicalEventKind::TurnStarted, 0), now);
    m.apply(ev(ordinary_tool("x"), 1), now);
    m.apply(
        ev(
            CanonicalEventKind::HumanAttentionRequested {
                kind: NeedsKind::Nudge,
                related_tool: None,
                text: None,
                detail: AttentionDetail::Primary,
            },
            2,
        ),
        now,
    );

    let t = m.apply(ev(CanonicalEventKind::TurnStarted, 3), now);
    let p = expect_snapshot(t.publication);
    assert!(
        matches!(p.attention, AttentionState::Running { .. }),
        "the uncorrelated wait must be retired, and the fresh turn is open"
    );
    assert!(
        !open_tools(&m).contains_key(&ToolId::new("x")),
        "containment: the second TurnStarted drops tool x from the prior turn"
    );
}

/// Scenario 4b: TurnEnded retires an uncorrelated wait. Containment changes
/// the outcome from the pre-rebuild behavior: `TurnEnded` now drops every
/// open tool (including x) by construction, so the session goes Idle rather
/// than staying Running with x open.
#[test]
fn turn_ended_retires_uncorrelated_wait_and_drops_open_tools() {
    let mut m = fresh_machine();
    let now = Instant::now();

    m.apply(ev(CanonicalEventKind::TurnStarted, 0), now);
    m.apply(ev(ordinary_tool("x"), 1), now);
    m.apply(
        ev(
            CanonicalEventKind::HumanAttentionRequested {
                kind: NeedsKind::Nudge,
                related_tool: None,
                text: None,
                detail: AttentionDetail::Primary,
            },
            2,
        ),
        now,
    );

    let t = m.apply(
        ev(
            CanonicalEventKind::TurnEnded {
                outcome: Some(TurnOutcome::Succeeded),
                attention: None,
                text: None,
            },
            3,
        ),
        now,
    );
    let p = expect_snapshot(t.publication);
    assert!(
        matches!(p.attention, AttentionState::Idle { .. }),
        "the uncorrelated wait must be retired, and containment drops tool x along with the turn"
    );
}

/// Scenario 4c: a new correlated request supersedes an existing
/// uncorrelated wait.
#[test]
fn new_correlated_request_supersedes_existing_uncorrelated_wait() {
    let mut m = fresh_machine();
    let now = Instant::now();
    let id = ToolId::new("y");

    m.apply(ev(CanonicalEventKind::TurnStarted, 0), now);
    m.apply(
        ev(
            CanonicalEventKind::HumanAttentionRequested {
                kind: NeedsKind::Nudge,
                related_tool: None,
                text: None,
                detail: AttentionDetail::Primary,
            },
            1,
        ),
        now,
    );
    m.apply(ev(ordinary_tool("y"), 2), now);

    let t = m.apply(
        ev(
            CanonicalEventKind::HumanAttentionRequested {
                kind: NeedsKind::Permission,
                related_tool: Some(id),
                text: Some("allow: y".to_string()),
                detail: AttentionDetail::Primary,
            },
            3,
        ),
        now,
    );
    assert!(t.semantic_change);
    let p = expect_snapshot(t.publication);
    // T19: badge identity, with the invariant asserted in the direction this
    // case is about — a correlated wait on an open tool must carry a basis
    // that is still live at publish time, or `W` would later erase a
    // genuinely blocked session.
    let AttentionState::NeedsYou {
        kind,
        turn_ended,
        liveness,
    } = p.attention
    else {
        panic!("expected a needs-you badge, got {:?}", p.attention);
    };
    assert_eq!(kind, NeedsKind::Permission);
    assert_eq!(turn_ended, ts(3));
    assert_eq!(
        liveness.category(ts(3)),
        Category::Running,
        "a wait masking an open turn must retain a live liveness basis"
    );
}

/// Scenario 5a: same-ID coalescing preserves the primary kind — a fallback
/// notification for the same tool must not downgrade it.
#[test]
fn same_id_coalescing_preserves_primary_kind_and_lets_primary_text_replace_fallback() {
    let mut m = fresh_machine();
    let now = Instant::now();
    let id = ToolId::new("q");

    m.apply(
        ev(
            CanonicalEventKind::ToolStarted {
                id: id.clone(),
                behavior: ToolBehavior::RequiresHumanInput(NeedsKind::Question),
                action: None,
                file: None,
            },
            0,
        ),
        now,
    );

    // A duplicate, less-specific fallback signal for the same tool must not
    // downgrade the primary kind.
    let t = m.apply(
        ev(
            CanonicalEventKind::HumanAttentionRequested {
                kind: NeedsKind::Nudge,
                related_tool: Some(id.clone()),
                text: Some("please respond".to_string()),
                detail: AttentionDetail::Fallback,
            },
            1,
        ),
        now,
    );
    assert_eq!(t.diagnostic, None);
    let p = expect_snapshot(t.publication);
    assert!(matches!(
        p.attention,
        AttentionState::NeedsYou {
            kind: NeedsKind::Question,
            ..
        }
    ));

    // A later primary signal for the same tool may still replace the text.
    let t2 = m.apply(
        ev(
            CanonicalEventKind::HumanAttentionRequested {
                kind: NeedsKind::Question,
                related_tool: Some(id),
                text: Some("which file?".to_string()),
                detail: AttentionDetail::Primary,
            },
            2,
        ),
        now,
    );
    assert!(t2.semantic_change);
}

/// Scenario 5b: a genuinely different (or unprovable no-id) second wait
/// preserves the first and returns an overlap diagnostic.
#[test]
fn overlapping_second_wait_is_rejected_and_the_first_wait_survives() {
    let mut m = fresh_machine();
    let now = Instant::now();
    let a = ToolId::new("a");
    let b = ToolId::new("b");

    m.apply(
        ev(
            CanonicalEventKind::ToolStarted {
                id: a,
                behavior: ToolBehavior::RequiresHumanInput(NeedsKind::Question),
                action: None,
                file: None,
            },
            0,
        ),
        now,
    );

    let t = m.apply(
        ev(
            CanonicalEventKind::HumanAttentionRequested {
                kind: NeedsKind::Permission,
                related_tool: Some(b),
                text: Some("a different prompt".to_string()),
                detail: AttentionDetail::Primary,
            },
            1,
        ),
        now,
    );
    assert_eq!(t.diagnostic, Some(Diagnostic::OverlappingHumanWait));
    assert!(!t.semantic_change);
    let p = expect_snapshot(t.publication);
    assert!(
        matches!(
            p.attention,
            AttentionState::NeedsYou {
                kind: NeedsKind::Question,
                ..
            }
        ),
        "the first wait must be preserved untouched"
    );
}

/// Scenario 6: ToolFinished closes only its own tool and clears the wait
/// only when its own ID matches.
#[test]
fn tool_finished_closes_only_its_own_tool_and_clears_wait_only_on_matching_id() {
    let mut m = fresh_machine();
    let now = Instant::now();
    let a = ToolId::new("a");
    let b = ToolId::new("b");

    m.apply(
        ev(
            CanonicalEventKind::ToolStarted {
                id: a.clone(),
                behavior: ToolBehavior::RequiresHumanInput(NeedsKind::Question),
                action: None,
                file: None,
            },
            0,
        ),
        now,
    );
    m.apply(ev(ordinary_tool("b"), 1), now);

    // Finishing the uncorrelated tool b must not touch the wait on a.
    let t1 = m.apply(
        ev(
            CanonicalEventKind::ToolFinished {
                id: b,
                outcome: ToolOutcome::Succeeded,
            },
            2,
        ),
        now,
    );
    let p1 = expect_snapshot(t1.publication);
    assert!(matches!(
        p1.attention,
        AttentionState::NeedsYou {
            kind: NeedsKind::Question,
            ..
        }
    ));

    // Finishing a (the wait's own tool) clears the wait.
    let t2 = m.apply(
        ev(
            CanonicalEventKind::ToolFinished {
                id: a,
                outcome: ToolOutcome::Succeeded,
            },
            3,
        ),
        now,
    );
    let p2 = expect_snapshot(t2.publication);
    assert!(!matches!(p2.attention, AttentionState::NeedsYou { .. }));
}

/// Scenario 6b: a *failed* ToolFinished for the wait's own tool preserves
/// the correlated wait — only Succeeded clears it (design §5.3: "a
/// successful terminal also clears"). This is a deliberate behavior change
/// from the pre-existing Claude adapter's generic any-outcome clearing.
#[test]
fn tool_finished_failed_preserves_correlated_human_wait() {
    let mut m = fresh_machine();
    let now = Instant::now();
    let id = ToolId::new("q");

    m.apply(
        ev(
            CanonicalEventKind::ToolStarted {
                id: id.clone(),
                behavior: ToolBehavior::RequiresHumanInput(NeedsKind::Question),
                action: None,
                file: None,
            },
            0,
        ),
        now,
    );

    let t = m.apply(
        ev(
            CanonicalEventKind::ToolFinished {
                id,
                outcome: ToolOutcome::Failed,
            },
            1,
        ),
        now,
    );
    assert!(t.semantic_change, "the tool was removed from the open set");
    let p = expect_snapshot(t.publication);
    assert!(
        matches!(
            p.attention,
            AttentionState::NeedsYou {
                kind: NeedsKind::Question,
                ..
            }
        ),
        "a failed outcome must NOT clear the correlated human wait"
    );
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

/// Scenario 7a: an observed-open turn preserves an existing event-start
/// basis and does not restart on an identical repeated poll.
#[test]
fn observed_open_turn_preserves_event_start_basis_and_does_not_restart() {
    let mut m = fresh_machine();
    let now = Instant::now();

    m.apply(ev(CanonicalEventKind::TurnStarted, 5), now);
    let t = m.apply(
        no_op_observation(
            10,
            ObservedTurn::OpenNow {
                observed_open_at: ts(10),
            },
        ),
        now,
    );

    assert!(
        !t.semantic_change,
        "an OpenNow poll while already open must not restart the basis"
    );
    let refreshed = expect_snapshot(t.publication);
    assert_eq!(refreshed.freshness_at, ts(10));
    assert_eq!(refreshed.activity_revision, 1);

    // Attention still reflects the original event-started basis (t=5), not
    // the later observation's timestamp (t=10) or the tool's own start (t=11)
    // — the liveness basis legitimately does track the fresher activity
    // (T01c), but `turn_started`, the display basis under test here, does
    // not move off the turn's own original event-start time.
    let t2 = m.apply(ev(ordinary_tool("x"), 11), now);
    let p2 = expect_snapshot(t2.publication);
    assert!(
        matches!(p2.attention, AttentionState::Running { turn_started, .. } if turn_started == ts(5)),
        "expected Running with turn_started == ts(5), got {:?}",
        p2.attention
    );
}

#[test]
fn rest_only_observed_open_turn_does_not_create_a_heartbeat_lease() {
    let mut m = fresh_machine();
    let now = Instant::now();

    let transition = m.apply(
        no_op_observation(
            10,
            ObservedTurn::OpenNow {
                observed_open_at: ts(10),
            },
        ),
        now,
    );

    assert!(transition.semantic_change);
    assert_eq!(m.next_heartbeat_due(), None);
    let projection = expect_snapshot(transition.publication);
    assert!(matches!(
        projection.attention,
        AttentionState::Running { .. }
    ));
}

/// R4's display-honesty requirement, machine-level: a session admitted
/// straight from `ObservedTurn::OpenNow` with no prior `TurnStarted` event
/// carries `turn_start_is_exact: false` — `mosaic::view` reads this to
/// withhold the displayed duration rather than render REST-observation
/// time as if it were the real turn start.
#[test]
fn rest_only_observed_open_turn_is_not_an_exact_basis() {
    let mut m = fresh_machine();
    let now = Instant::now();

    let transition = m.apply(
        no_op_observation(
            10,
            ObservedTurn::OpenNow {
                observed_open_at: ts(10),
            },
        ),
        now,
    );

    let projection = expect_snapshot(transition.publication);
    assert!(
        matches!(
            projection.attention,
            AttentionState::Running {
                turn_start_is_exact: false,
                ..
            }
        ),
        "expected an inexact basis for a pure REST discovery, got {:?}",
        projection.attention
    );
}

/// Contrast case: a real `TurnStarted` event carries `turn_start_is_exact:
/// true` — the display's duration is only withheld for the REST-observed
/// case above, never for a genuine event-evidenced turn.
#[test]
fn event_started_turn_is_an_exact_basis() {
    let mut m = fresh_machine();
    let now = Instant::now();

    let t = m.apply(ev(CanonicalEventKind::TurnStarted, 5), now);
    let projection = expect_snapshot(t.publication);
    assert!(
        matches!(
            projection.attention,
            AttentionState::Running {
                turn_start_is_exact: true,
                ..
            }
        ),
        "expected an exact basis for a real TurnStarted event, got {:?}",
        projection.attention
    );
}

/// Scenario 7b: an observed terminal closes the turn. Containment
/// (`tasks/2026-09-14-invariant-rebuild/design.md`) changes this from the
/// pre-rebuild "leaves any open tool untouched": `ClosedNow` on a `Running`
/// phase now drops every open tool by construction, same as `TurnEnded`.
#[test]
fn observed_terminal_closes_the_turn_and_drops_open_tools() {
    let mut m = fresh_machine();
    let now = Instant::now();

    m.apply(ev(CanonicalEventKind::TurnStarted, 0), now);
    m.apply(ev(ordinary_tool("z"), 1), now);

    let t = m.apply(
        no_op_observation(
            5,
            ObservedTurn::ClosedNow {
                status_since: ts(5),
                outcome: Some(TurnOutcome::Succeeded),
                attention: None,
            },
        ),
        now,
    );
    let p = expect_snapshot(t.publication);
    assert!(
        matches!(p.attention, AttentionState::Idle { .. }),
        "containment: ClosedNow drops tool z along with the turn"
    );
}

/// Scenario 7c: a failed/unknown observed field keeps prior state, while
/// explicit absence (`Clear`) actually clears it.
#[test]
fn failed_observed_field_keeps_prior_state_and_explicit_absence_clears_it() {
    let mut m = fresh_machine();
    let now = Instant::now();

    let set = observation(
        0,
        CanonicalEventKind::SessionObserved {
            source_updated_at: ts(0),
            descriptor: DescriptorObservation {
                wire_title: ObservedField::Keep,
            },
            turn: ObservedTurn::NoTurnFact,
            content: ContentObservation {
                last_user_prompt: ObservedField::Set("hi".to_string()),
                final_assistant_text: ObservedField::Keep,
            },
        },
    );
    let t1 = m.apply(set, now);
    let p1 = expect_snapshot(t1.publication);
    assert_eq!(p1.last_user_prompt.as_deref(), Some("hi"));

    // A failed dependent fetch maps to Keep — prior value survives and the
    // observation is a semantic no-op, while its newer authoritative source
    // timestamp still refreshes W without advancing activity revision.
    let t2 = m.apply(no_op_observation(1, ObservedTurn::NoTurnFact), now);
    assert!(!t2.semantic_change);
    let p2 = expect_snapshot(t2.publication);
    assert_eq!(p2.last_user_prompt.as_deref(), Some("hi"));
    assert_eq!(p2.freshness_at, ts(1));
    assert_eq!(p2.activity_revision, 1);

    // Explicit absence clears it.
    let clear = observation(
        2,
        CanonicalEventKind::SessionObserved {
            source_updated_at: ts(2),
            descriptor: DescriptorObservation {
                wire_title: ObservedField::Keep,
            },
            turn: ObservedTurn::NoTurnFact,
            content: ContentObservation {
                last_user_prompt: ObservedField::Clear,
                final_assistant_text: ObservedField::Keep,
            },
        },
    );
    let t3 = m.apply(clear, now);
    let p3 = expect_snapshot(t3.publication);
    assert_eq!(p3.last_user_prompt, None);
}

/// Scenario 8a: `HumanAttentionResolved(x)` is a no-op when the active wait
/// is uncorrelated (related_tool: None) — contract AC7's "uncorrelated" case.
#[test]
fn human_attention_resolved_is_no_op_for_uncorrelated_wait() {
    let mut m = fresh_machine();
    let now = Instant::now();

    m.apply(
        ev(
            CanonicalEventKind::HumanAttentionRequested {
                kind: NeedsKind::Nudge,
                related_tool: None,
                text: None,
                detail: AttentionDetail::Primary,
            },
            0,
        ),
        now,
    );

    let t = m.apply(
        ev(
            CanonicalEventKind::HumanAttentionResolved {
                related_tool: ToolId::new("anything"),
            },
            1,
        ),
        now,
    );
    assert!(
        !t.semantic_change,
        "resolving against an uncorrelated wait must be a no-op"
    );
    let p = expect_snapshot(t.publication);
    assert!(
        matches!(p.attention, AttentionState::NeedsYou { .. }),
        "the uncorrelated wait must survive"
    );
}

/// Scenario 8b: `HumanAttentionResolved(a)` clears only a wait correlated to
/// `a`, leaves tool `a` open, and is a no-op for a mismatch.
#[test]
fn human_attention_resolved_clears_only_the_matching_wait_and_leaves_the_tool_open() {
    let mut m = fresh_machine();
    let now = Instant::now();
    let a = ToolId::new("a");

    m.apply(
        ev(
            CanonicalEventKind::ToolStarted {
                id: a.clone(),
                behavior: ToolBehavior::RequiresHumanInput(NeedsKind::Permission),
                action: None,
                file: None,
            },
            0,
        ),
        now,
    );

    let mismatched = ToolId::new("other");
    let t0 = m.apply(
        ev(
            CanonicalEventKind::HumanAttentionResolved {
                related_tool: mismatched,
            },
            1,
        ),
        now,
    );
    assert!(!t0.semantic_change);
    let p0 = expect_snapshot(t0.publication);
    assert!(
        matches!(p0.attention, AttentionState::NeedsYou { .. }),
        "a mismatched resolve must not clear the wait"
    );

    let t1 = m.apply(
        ev(
            CanonicalEventKind::HumanAttentionResolved { related_tool: a },
            2,
        ),
        now,
    );
    assert!(t1.semantic_change);
    let p1 = expect_snapshot(t1.publication);
    assert!(
        matches!(p1.attention, AttentionState::Running { .. }),
        "tool a must still be open"
    );
}

/// Scenario 9: activity_revision / last_semantic_change_at / publication
/// freshness stay independently correct.
#[test]
fn activity_revision_and_semantic_change_are_independent_of_each_other() {
    let mut m = fresh_machine();
    let now = Instant::now();

    let t1 = m.apply(ev(CanonicalEventKind::TurnStarted, 1), now);
    assert_eq!(t1.activity_revision, 1);
    assert!(t1.activity_advanced);
    assert!(t1.semantic_change);

    // An unchanged ExternalObservation: neither revision nor semantic_change move.
    let t2 = m.apply(
        no_op_observation(
            2,
            ObservedTurn::OpenNow {
                observed_open_at: ts(2),
            },
        ),
        now,
    );
    assert_eq!(t2.activity_revision, 1);
    assert!(!t2.activity_advanced);
    assert!(!t2.semantic_change);

    // A refused ExternalEvent (mismatched resolve) still advances revision
    // once, with no semantic change.
    let t3 = m.apply(
        ev(
            CanonicalEventKind::HumanAttentionResolved {
                related_tool: ToolId::new("nope"),
            },
            3,
        ),
        now,
    );
    assert_eq!(t3.activity_revision, 2);
    assert!(t3.activity_advanced);
    assert!(!t3.semantic_change);

    // A changed ExternalObservation advances revision and marks semantic change.
    let t4 = m.apply(
        observation(
            4,
            CanonicalEventKind::SessionObserved {
                source_updated_at: ts(4),
                descriptor: DescriptorObservation {
                    wire_title: ObservedField::Set("title".to_string()),
                },
                turn: ObservedTurn::NoTurnFact,
                content: ContentObservation {
                    last_user_prompt: ObservedField::Keep,
                    final_assistant_text: ObservedField::Keep,
                },
            },
        ),
        now,
    );
    assert_eq!(t4.activity_revision, 3);
    assert!(t4.activity_advanced);
    assert!(t4.semantic_change);
}

/// Scenario 10a: a terminal for an unknown/never-open tool id advances
/// revision once without mutating state.
#[test]
fn unknown_terminal_advances_revision_once_without_mutating_state() {
    let mut m = fresh_machine();
    let now = Instant::now();

    let t = m.apply(
        ev(
            CanonicalEventKind::ToolFinished {
                id: ToolId::new("ghost"),
                outcome: ToolOutcome::Succeeded,
            },
            1,
        ),
        now,
    );
    assert_eq!(t.activity_revision, 1);
    assert!(!t.semantic_change);
    assert_eq!(t.diagnostic, None);
}

/// Scenario 10b: a duplicate identical tool start is a semantic no-op but
/// still advances revision once.
#[test]
fn duplicate_identical_tool_start_is_a_semantic_no_op() {
    let mut m = fresh_machine();
    let now = Instant::now();
    let id = ToolId::new("a");
    let start = |action: &str| CanonicalEventKind::ToolStarted {
        id: id.clone(),
        behavior: ToolBehavior::Ordinary,
        action: Some(action.to_string()),
        file: None,
    };

    m.apply(ev(start("x"), 0), now);
    let t = m.apply(ev(start("x"), 1), now);

    assert_eq!(t.activity_revision, 2);
    assert!(!t.semantic_change);
    assert_eq!(t.diagnostic, None);
}

/// Scenario 10c: a conflicting duplicate tool start is rejected without
/// mutation, but still advances revision once.
#[test]
fn conflicting_duplicate_tool_start_is_rejected_without_mutation() {
    let mut m = fresh_machine();
    let now = Instant::now();
    let id = ToolId::new("a");
    let start = |action: &str| CanonicalEventKind::ToolStarted {
        id: id.clone(),
        behavior: ToolBehavior::Ordinary,
        action: Some(action.to_string()),
        file: None,
    };

    m.apply(ev(start("x"), 0), now);
    let t = m.apply(ev(start("y"), 1), now);

    assert_eq!(t.activity_revision, 2);
    assert!(!t.semantic_change);
    assert_eq!(t.diagnostic, Some(Diagnostic::ConflictingToolStart));
    let p = expect_snapshot(t.publication);
    assert_eq!(
        p.current_action.as_deref(),
        Some("x"),
        "the conflicting start must not overwrite current_action"
    );
}

/// Scenario 10d: the 65th open-tool start is rejected without evicting
/// earlier tools; a retained id's terminal still applies.
#[test]
fn sixty_fifth_open_tool_start_is_rejected_without_evicting_existing_tools() {
    let mut m = fresh_machine();
    let now = Instant::now();

    for i in 0..MAX_OPEN_TOOLS_PER_SESSION {
        let t = m.apply(ev(ordinary_tool(&format!("t{i}")), i as i64), now);
        assert!(t.semantic_change, "tool {i} should have opened normally");
    }

    let excess = m.apply(ev(ordinary_tool("t64"), 64), now);
    assert_eq!(excess.diagnostic, Some(Diagnostic::OpenToolLimitExceeded));
    assert!(!excess.semantic_change);
    assert_eq!(
        excess.activity_revision,
        (MAX_OPEN_TOOLS_PER_SESSION + 1) as u64
    );

    // A retained id's terminal still applies.
    let t = m.apply(
        ev(
            CanonicalEventKind::ToolFinished {
                id: ToolId::new("t0"),
                outcome: ToolOutcome::Succeeded,
            },
            65,
        ),
        now,
    );
    assert!(t.semantic_change);
    // The open turn/tool set is still non-empty, so heartbeat eligibility persists.
    assert!(m.next_heartbeat_due().is_some());
}

/// Scenario 11: SessionEnded returns Gone in the Transition.
#[test]
fn session_ended_returns_gone() {
    let mut m = fresh_machine();
    let now = Instant::now();

    m.apply(ev(CanonicalEventKind::TurnStarted, 0), now);
    assert!(m.next_heartbeat_due().is_some());

    let t = m.apply(ev(CanonicalEventKind::SessionEnded, 1), now);
    assert!(matches!(t.publication, Publication::Gone));
    assert_eq!(
        m.next_heartbeat_due(),
        None,
        "SessionEnded must cancel any pending heartbeat lease"
    );
}

/// Scenario 12: current_action survives tool/turn terminals and is rotated
/// only by the next tool start.
#[test]
fn current_action_survives_terminals_and_rotates_only_on_next_tool_start() {
    let mut m = fresh_machine();
    let now = Instant::now();
    let a = ToolId::new("a");

    m.apply(ev(CanonicalEventKind::TurnStarted, 0), now);
    m.apply(
        ev(
            CanonicalEventKind::ToolStarted {
                id: a.clone(),
                behavior: ToolBehavior::Ordinary,
                action: Some("edit: foo".to_string()),
                file: None,
            },
            1,
        ),
        now,
    );

    let t1 = m.apply(
        ev(
            CanonicalEventKind::ToolFinished {
                id: a,
                outcome: ToolOutcome::Succeeded,
            },
            2,
        ),
        now,
    );
    let p1 = expect_snapshot(t1.publication);
    assert_eq!(p1.current_action.as_deref(), Some("edit: foo"));

    let t2 = m.apply(
        ev(
            CanonicalEventKind::TurnEnded {
                outcome: Some(TurnOutcome::Succeeded),
                attention: None,
                text: None,
            },
            3,
        ),
        now,
    );
    let p2 = expect_snapshot(t2.publication);
    assert_eq!(
        p2.current_action.as_deref(),
        Some("edit: foo"),
        "a turn terminal must not clear current_action"
    );
    assert!(
        p2.recent_actions.is_empty(),
        "nothing has rotated it into the ring yet"
    );

    let b = ToolId::new("b");
    let t3 = m.apply(
        ev(
            CanonicalEventKind::ToolStarted {
                id: b,
                behavior: ToolBehavior::Ordinary,
                action: Some("edit: bar".to_string()),
                file: None,
            },
            4,
        ),
        now,
    );
    let p3 = expect_snapshot(t3.publication);
    assert_eq!(p3.current_action.as_deref(), Some("edit: bar"));
    assert_eq!(
        p3.recent_actions,
        vec!["edit: foo".to_string()],
        "only the next tool start rotates it"
    );
}

/// `SessionStarted` establishes descriptor facts (CONTRACT GUARANTEE), and
/// repeating an identical descriptor is a semantic no-op even though it is
/// an `ExternalEvent` (revision still advances once — that half is already
/// covered by the activity-revision test above).
#[test]
fn session_started_sets_descriptor_and_is_idempotent_for_an_identical_repeat() {
    let mut m = fresh_machine();
    let now = Instant::now();

    let descriptor = Descriptor {
        wire_title: Some("my session".to_string()),
    };
    let t1 = m.apply(
        ev(
            CanonicalEventKind::SessionStarted {
                descriptor: descriptor.clone(),
            },
            0,
        ),
        now,
    );
    assert!(t1.semantic_change);
    let p1 = expect_snapshot(t1.publication);
    assert_eq!(p1.wire_title.as_deref(), Some("my session"));

    let t2 = m.apply(
        ev(CanonicalEventKind::SessionStarted { descriptor }, 1),
        now,
    );
    assert!(
        !t2.semantic_change,
        "an identical descriptor must be a semantic no-op"
    );
}

/// `ToolProgressed` refreshes real-activity time but never invents or
/// mutates a missing tool (CONTRACT GUARANTEE/FAILURE BEHAVIOR) — neither a
/// known nor an unknown id produces a semantic change, since there is no
/// per-tool field for it to update.
#[test]
fn tool_progressed_never_mutates_state_known_or_unknown_id() {
    let mut m = fresh_machine();
    let now = Instant::now();
    let id = ToolId::new("a");

    m.apply(ev(ordinary_tool("a"), 0), now);

    let known = m.apply(ev(CanonicalEventKind::ToolProgressed { id }, 1), now);
    assert!(!known.semantic_change);

    m.apply(
        observation(
            2,
            CanonicalEventKind::SessionObservationUnavailable {
                source_updated_at: None,
            },
        ),
        now,
    );
    let unknown = m.apply(
        ev(
            CanonicalEventKind::ToolProgressed {
                id: ToolId::new("ghost"),
            },
            3,
        ),
        now,
    );
    assert!(!unknown.semantic_change);
    assert_eq!(unknown.diagnostic, None);
    assert_eq!(
        expect_snapshot(unknown.publication).observation,
        ObservationStatus::Unavailable
    );
}

// ---------------------------------------------------------------------------
// Liveness lease (`tasks/2026-09-10-liveness-lease-implementation.plan.md`).
// Every M1-tagged property in `tasks/2026-09-10-liveness-lease/spike-
// properties.md`, ported from the actual spike file
// (`tasks/2026-09-10-liveness-lease/spikes/spike_claude_invariants.py`) this
// module's tests are proven against. This repo has no Hypothesis-equivalent
// property-testing dependency (CLAUDE.md: no deps without justification), so
// the spike's randomized-trial properties (INV1/INV2/INV4/INV5) are ported
// as a handful of concrete representative cases rather than fuzzed trials —
// each test's doc comment names its spike id and origin.
// ---------------------------------------------------------------------------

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

/// CLAUDE-INV3: a freshly constructed machine with zero events applied
/// reports Unknown at any query time, immediately and for all future times
/// (ported from
/// `spike_claude_invariants.py::test_inv3_fresh_model_is_unknown`).
#[test]
fn claude_inv3_fresh_machine_reports_unknown_at_any_time() {
    let m = fresh_machine();
    assert_eq!(m.state.category(ts(0)), Category::Unknown);
    assert_eq!(m.state.category(ts(1_000_000_000)), Category::Unknown);
}

/// CLAUDE-INV1 + CLAUDE-INV2: once a turn or tool has been open longer than
/// MAX_LIFETIME with no further events, category must not report Running,
/// and must honestly report Stale (residue still recorded) rather than a
/// false Idle/Unknown (ported from
/// `spike_claude_invariants.py::test_inv1_and_inv2_bounded_and_honest`).
#[test]
fn claude_inv1_inv2_open_turn_expires_to_stale_not_running_or_idle() {
    let mut m = fresh_machine();
    let now = Instant::now();
    m.apply(ev(CanonicalEventKind::TurnStarted, 0), now);
    let far_future = ts(MAX_LIFETIME_MILLIS + 1);
    assert_ne!(m.state.category(far_future), Category::Running);
    assert_eq!(
        m.state.category(far_future),
        Category::Stale,
        "an open turn past MAX_LIFETIME with nothing else must read Stale, not Running/Idle/Unknown"
    );
}

/// CLAUDE-INV1 + CLAUDE-INV2 (tool variant), REVISED under containment
/// (`tasks/2026-09-14-invariant-rebuild/design.md`): the pre-rebuild spike
/// property this ported was "an open tool outliving its own turn's close
/// still honestly reads Stale once expired, never a false Idle" — that
/// scenario is now structurally impossible. `TurnEnded` unconditionally
/// drops every open tool (containment: nothing can outlive its turn), so a
/// tool that never got its own terminal before `TurnEnded` is honestly
/// reported `Idle` immediately, not carried forward as Stale residue. This
/// is the design's accepted S12 tradeoff (pressure-test table): a whole-turn
/// terminal is authoritative turn-closure evidence that outranks a
/// lingering, unterminated tool record.
#[test]
fn containment_turn_ended_drops_unterminated_tool_and_reads_idle_not_stale() {
    let mut m = fresh_machine();
    let now = Instant::now();
    m.apply(ev(CanonicalEventKind::TurnStarted, 0), now);
    m.apply(ev(ordinary_tool("orphan"), 1), now);
    m.apply(ev(turn_ended_ok(), 2), now);

    assert!(
        matches!(m.state.phase, Phase::Idle { .. }),
        "containment: TurnEnded drops the never-finished tool by construction"
    );
    assert_eq!(
        m.state.category(ts(2)),
        Category::Idle,
        "honest Idle immediately, not a lingering Stale, once containment has dropped the tool"
    );
    let far_future = ts(2 + MAX_LIFETIME_MILLIS + 1);
    assert_eq!(
        m.state.category(far_future),
        Category::Idle,
        "still honestly Idle at any later query time (CLAUDE-INV5)"
    );
}

/// CLAUDE-INV4: for a turn that keeps receiving tool start/stop pairs at
/// gaps below MAX_LIFETIME, category stays Running continuously — the lease
/// never falsely expires while genuine activity keeps arriving inside the
/// bound (ported from
/// `spike_claude_invariants.py::test_inv4_no_premature_staleness_on_healthy_stream`).
#[test]
fn claude_inv4_no_premature_staleness_on_healthy_stream() {
    let mut m = fresh_machine();
    let now = Instant::now();
    m.apply(ev(CanonicalEventKind::TurnStarted, 0), now);
    let mut t: i64 = 0;
    for i in 0..20 {
        t += (MAX_LIFETIME_MILLIS * 9) / 10;
        let id = format!("t{i}");
        m.apply(ev(ordinary_tool(&id), t), now);
        m.apply(ev(tool_finished(&id), t), now);
        assert_eq!(
            m.state.category(ts(t)),
            Category::Running,
            "INV4 violated at t={t}"
        );
    }
}

/// CLAUDE-INV5: once idle-eligible with nothing blocking, a session can
/// never be permanently prevented from reporting Idle by time alone — Idle
/// holds at every later query time too, not just the one it first appears
/// at (ported from
/// `spike_claude_invariants.py::test_inv5_no_permanent_idle_block_event_independent`,
/// as one representative adversarial case: a duplicate tool start plus
/// reordering-shaped completion).
#[test]
fn claude_inv5_idle_is_never_permanently_blocked_by_time_alone() {
    let mut m = fresh_machine();
    let now = Instant::now();
    m.apply(ev(CanonicalEventKind::TurnStarted, 0), now);
    m.apply(ev(ordinary_tool("a"), 1), now);
    m.apply(ev(ordinary_tool("a"), 1), now); // duplicate start, idempotent
    m.apply(ev(tool_finished("a"), 2), now);
    m.apply(ev(turn_ended_ok(), 3), now);

    assert_eq!(m.state.category(ts(3)), Category::Idle);
    assert_eq!(
        m.state.category(ts(3 + MAX_LIFETIME_MILLIS)),
        Category::Idle
    );
    assert_eq!(
        m.state.category(ts(3 + 10 * MAX_LIFETIME_MILLIS)),
        Category::Idle,
        "Idle must hold at any future query time once genuinely reached"
    );
}

/// CLAUDE-SCN1: an orphaned open tool with no matching close ages into
/// Stale by wall-clock time alone (no event needed to notice it); a
/// subsequent healthy turn still reaches Idle correctly (ported from
/// `spike_claude_invariants.py::demo_scenario1_time_based_expiry_no_event_required`).
#[test]
fn claude_scn1_orphaned_tool_ages_to_stale_then_healthy_turn_still_reaches_idle() {
    let mut m = fresh_machine();
    let now = Instant::now();
    m.apply(ev(CanonicalEventKind::TurnStarted, 0), now);
    m.apply(ev(ordinary_tool("orphan"), 1), now);

    let t_expired = 1 + MAX_LIFETIME_MILLIS + 1;
    assert_eq!(
        m.state.category(ts(t_expired)),
        Category::Stale,
        "no event needed to notice expiry"
    );
    // Containment means nothing removes an orphaned tool except an actual
    // turn boundary (Idle transition) -- confirms the orphan is still
    // recorded, unremoved, at the moment it reads Stale.
    assert!(open_tools(&m).contains_key(&ToolId::new("orphan")));

    m.apply(ev(CanonicalEventKind::TurnStarted, t_expired + 10), now);
    m.apply(ev(ordinary_tool("fresh1"), t_expired + 11), now);
    m.apply(ev(tool_finished("fresh1"), t_expired + 12), now);
    m.apply(ev(turn_ended_ok(), t_expired + 13), now);
    assert_eq!(m.state.category(ts(t_expired + 13)), Category::Idle);
}

/// CLAUDE-SCN2: an unmatched terminal (its opener never arrives) is a
/// Category-level no-op — a subsequent healthy turn still reaches Idle
/// correctly (ported from
/// `spike_claude_invariants.py::demo_scenario2_reordering_self_heals_by_time_alone`).
/// Note: the spike's v5 model additionally records this as a short-TTL
/// tombstone (CLAUDE-T4/T5, M2 scope, not built in this task); `category()`
/// never inspects tombstones in the spike either, so this task's
/// tombstone-free `on_tool_finished` (a pure no-op for an unmatched id)
/// already satisfies the Category-level claim this demo actually proves.
#[test]
fn claude_scn2_unmatched_terminal_does_not_block_a_later_healthy_idle() {
    let mut m = fresh_machine();
    let now = Instant::now();
    m.apply(ev(CanonicalEventKind::TurnStarted, 0), now);
    m.apply(ev(tool_finished("race"), 1), now); // unmatched close: real no-op, no residue

    let t_expired = 1 + MAX_LIFETIME_MILLIS + 1;
    m.apply(ev(CanonicalEventKind::TurnStarted, t_expired + 10), now);
    m.apply(ev(ordinary_tool("fresh2"), t_expired + 11), now);
    m.apply(ev(tool_finished("fresh2"), t_expired + 12), now);
    m.apply(ev(turn_ended_ok(), t_expired + 13), now);
    assert_eq!(m.state.category(ts(t_expired + 13)), Category::Idle);
}

/// CLAUDE-SCN3, REVERSED under containment
/// (`tasks/2026-09-14-invariant-rebuild/design.md`): the pre-rebuild spike
/// property this ported was "a `TurnEnded` racing ahead of its own turn's
/// still-in-flight tool-finish must not prematurely clear the tool's veto —
/// category stays Running until the tool's own terminal arrives" (ported
/// from
/// `spike_claude_invariants.py::demo_scenario3_stop_races_ahead_of_its_own_posttooluse`).
/// That veto is gone by design: the transition table's `Running | TurnEnded
/// | Idle` row is unconditional — "Drop all open_tools (containment)" — so a
/// tool racing behind its own turn's `TurnEnded` no longer blocks Idle; it is
/// dropped along with the turn (pressure-test table, S12: "Idle transition
/// drops tools | Yes"). The tool's own subsequent terminal (if it arrives at
/// all) is now a no-op against an already-Idle session.
#[test]
fn claude_scn3_turn_end_racing_ahead_of_tool_finish_now_drops_the_tool_and_reads_idle() {
    let mut m = fresh_machine();
    let now = Instant::now();
    m.apply(ev(CanonicalEventKind::TurnStarted, 0), now);
    m.apply(ev(ordinary_tool("racing_tool"), 1), now);
    m.apply(ev(turn_ended_ok(), 2), now);

    assert_eq!(
        m.state.category(ts(2)),
        Category::Idle,
        "containment: TurnEnded drops racing_tool, no veto survives to block Idle"
    );
    assert!(m.state.idle_via_event);

    // The tool's own terminal, arriving after the turn already closed, is a
    // no-op against an id that containment already dropped.
    let t = m.apply(ev(tool_finished("racing_tool"), 3), now);
    assert!(!t.semantic_change);
    assert_eq!(m.state.category(ts(3)), Category::Idle);
}

/// CLAUDE-T2: an 8-hour real-time gap with zero events reads Stale on
/// "wake" once past MAX_LIFETIME, no wake-triggering event required; the
/// same session still correctly reads Running at any point before the gap
/// exceeds the bound (ported from
/// `spike_claude_invariants.py::demo_wallclock_sleep_gap_expires_on_wake_not_before`).
#[test]
fn claude_t2_wallclock_sleep_gap_expires_on_wake_not_before() {
    let mut m = fresh_machine();
    let now = Instant::now();
    m.apply(ev(CanonicalEventKind::TurnStarted, 0), now);
    m.apply(ev(ordinary_tool("build"), 1), now);

    let t_asleep = 1 + 8 * 3600 * 1000; // 8 hours, zero events the whole time
    assert_eq!(
        m.state.category(ts(t_asleep)),
        Category::Stale,
        "an 8h zero-event gap must read Stale on wake, no wake-triggering event required"
    );
    assert_eq!(
        m.state.category(ts(1 + MAX_LIFETIME_MILLIS - 1)),
        Category::Running,
        "still correctly Running for the whole real window before the gap exceeded the bound"
    );
}

/// CLAUDE-T3: the lease basis is always the event's own `observed_at`
/// timestamp, never `apply()`'s own wall-clock `now: Instant` (used only
/// for `next_heartbeat_due`) — a tool-start whose event-time is t=10, whose
/// `apply()` call happens to be invoked much later in wall-clock terms,
/// stores exactly t=10 as its basis and is judged expired/fresh purely
/// relative to t=10 (ported from
/// `spike_claude_invariants.py::demo_event_time_is_the_basis_not_processing_order`).
#[test]
fn claude_t3_lease_basis_is_event_time_not_apply_call_time() {
    let mut m = fresh_machine();
    let call_time_a = Instant::now();
    // apply()'s wall-clock `now` is deliberately far LATER than the
    // event's own timestamp below -- if the lease basis were wrongly
    // derived from this call-time `Instant` instead of `event.observed_at`,
    // the entry would look freshly opened at call time instead of at its
    // true event-time (t=10).
    let call_time_b = call_time_a + Duration::from_secs(490);

    m.apply(ev(CanonicalEventKind::TurnStarted, 0), call_time_a);
    m.apply(ev(ordinary_tool("delayed"), 10), call_time_b);

    assert_eq!(
        open_tools(&m)[&ToolId::new("delayed")].started_at,
        ts(10),
        "the stored basis must be exactly the event's own timestamp, regardless of apply()'s call-time Instant"
    );
    assert_eq!(
        m.state.category(ts(10 + MAX_LIFETIME_MILLIS - 1)),
        Category::Running,
        "still within the bound measured from the event's own t=10"
    );
    assert_eq!(
        m.state.category(ts(10 + MAX_LIFETIME_MILLIS + 1)),
        Category::Stale,
        "expired measured from the event's own t=10 -- confirms event-time, not call-time, is the basis"
    );
}

/// CLAUDE-T6: constructing a brand-new machine (crash/restart) after any
/// prior event sequence reports Unknown immediately, with `open_tools`
/// empty — no state leaks across a restart (ported from
/// `spike_claude_invariants.py::test_crash_restart_no_state_leakage`;
/// tombstones are M2 scope, not built in this task, so this port omits
/// that half of the spike's assertion).
#[test]
fn claude_t6_fresh_machine_after_restart_has_no_leaked_state() {
    let mut m1 = fresh_machine();
    let now = Instant::now();
    m1.apply(ev(CanonicalEventKind::TurnStarted, 0), now);
    m1.apply(ev(ordinary_tool("x"), 1), now);
    assert!(!open_tools(&m1).is_empty());

    // CRASH == a fresh SessionMachine::new(), the same construction path
    // the registry uses on a real restart -- an independently owned
    // SessionState, sharing no memory with m1's.
    let m2 = fresh_machine();
    assert_eq!(m2.state.category(ts(0)), Category::Unknown);
    assert!(
        matches!(m2.state.phase, Phase::Idle { .. }),
        "no leaked open_tools across restart -- a fresh machine starts Idle, which structurally has none"
    );
    assert!(!m2.state.idle_via_event);
}

/// CLAUDE-T7: while the lease blocks, `displayed_last_updated()` reports
/// the normal heartbeat-driven value (`last_activity_at`); once expired, it
/// falls back to `last_semantic_change_at` (the last REAL change) instead
/// of staying frozen — and this can step BACKWARD across the expiry
/// boundary (ported from
/// `spike_claude_invariants.py::demo_last_updated_falls_back_to_semantic_change_on_expiry`).
/// `MAX_LIFETIME_MILLIS` (45 min) is strictly greater than the 4ms gap
/// between the semantic-change basis (t=1) and the heartbeat basis (t=5)
/// this test drives, per the Review Frame's "MAX_LIFETIME strictly greater
/// than W" note.
///
/// Note: the spike's own demo uses a tool *finish* as its "renews activity,
/// not semantic change" vehicle — but real `on_tool_finished` always
/// returns `ReduceOutcome::changed()` when a tracked tool is genuinely
/// removed (design plan rule 5's own note: this field "confirmed to
/// advance on tool completion too, not just tool/turn start"), unlike the
/// spike's Python model, which explicitly does not advance
/// `last_semantic_change_at` on a tool finish. This test uses a duplicate
/// `ToolStarted` instead (CLAUDE-T9's own vehicle) to get the same
/// "activity renews, semantic change does not" gap in terms real code
/// actually produces.
#[test]
fn claude_t7_displayed_last_updated_falls_back_and_steps_backward_on_expiry() {
    let mut m = fresh_machine();
    let now = Instant::now();
    m.apply(ev(CanonicalEventKind::TurnStarted, 0), now); // last_semantic_change_at = 0
    m.apply(ev(ordinary_tool("toolA"), 1), now); // last_semantic_change_at = 1
                                                 // A duplicate ToolStarted (matching facts): idempotent, renews
                                                 // last_activity_at to 5 but leaves last_semantic_change_at at 1.
                                                 // The turn (and the tool) are still open, so the lease blocks
                                                 // until 5 + MAX_LIFETIME.
    m.apply(ev(ordinary_tool("toolA"), 5), now);

    let just_before_expiry = ts(5 + MAX_LIFETIME_MILLIS - 1);
    assert_eq!(m.state.category(just_before_expiry), Category::Running);
    let displayed_before = m.state.displayed_last_updated(just_before_expiry);
    assert_eq!(
        displayed_before,
        ts(5),
        "while blocking, the heartbeat-driven value (last_activity_at=5) is shown"
    );

    let just_after_expiry = ts(5 + MAX_LIFETIME_MILLIS + 1);
    assert_eq!(m.state.category(just_after_expiry), Category::Stale);
    let displayed_after = m.state.displayed_last_updated(just_after_expiry);
    assert_eq!(
        displayed_after,
        ts(1),
        "once expired, falls back to last_semantic_change_at=1, the last real event"
    );
    assert!(
        displayed_after < displayed_before,
        "steps BACKWARD across the expiry boundary: {displayed_after:?} should be < {displayed_before:?}"
    );
}

/// CLAUDE-T8A (static single-write-site guard, whole-crate scope): a
/// source-text scan across every `.rs` file in this crate finds exactly two
/// *renewal* assignment sites for `last_activity_at` — one inside
/// `SessionMachine::apply()` (this module) and one inside
/// `Fence::accept_sse`'s success path (`opencode/mapper.rs`). Fails if a
/// third write site (e.g. a `heartbeat_tick`-originated one) is ever
/// introduced anywhere in the crate. Mirrors the spike's own AST-based
/// single-write-site guard
/// (`spike_claude_invariants.py::test_last_activity_at_has_exactly_one_write_site`),
/// ported as a text scan since this crate has no Rust-AST-parsing
/// dependency to justify adding for one test.
///
/// Post-Phase-enum note (`tasks/2026-09-14-invariant-rebuild/design.md`):
/// `last_activity_at` now lives inside `Phase::Running` and can only be
/// mutated through a destructured `&mut Timestamp` binding (`*last_activity_at
/// = ...`), never dot syntax, inside this module — `mapper.rs`'s unrelated
/// `SessionFence::last_activity_at` field keeps its original dot-syntax site.
/// The scan matches both idioms so it still catches a genuine third renewal
/// site in either style; `Phase::Running { last_activity_at: at, .. }`-shaped
/// struct-literal *initializations* (at every Idle->Running transition) do
/// not match either needle — they establish a fresh phase's starting lease,
/// not a renewal, and are immediately followed by this same renewal write in
/// `apply()`'s post-`reduce()` bookkeeping.
#[test]
fn claude_t8a_last_activity_at_has_exactly_two_write_sites_in_the_whole_crate() {
    fn collect_rs_files(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(dir).expect("read_dir") {
            let entry = entry.expect("dir entry");
            let path = entry.path();
            if path.is_dir() {
                collect_rs_files(&path, out);
            } else if path.extension().is_some_and(|ext| ext == "rs")
                // Exclude *_tests.rs: this very test's own source contains the
                // needles as string literals, which would otherwise self-match.
                && !path
                    .file_name()
                    .is_some_and(|n| n.to_string_lossy().ends_with("_tests.rs"))
            {
                out.push(path);
            }
        }
    }

    let src_root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    collect_rs_files(&src_root, &mut files);

    let needles = [".last_activity_at = ", "*last_activity_at = "];
    let mut sites: Vec<(std::path::PathBuf, usize)> = Vec::new();
    for path in files {
        let text = std::fs::read_to_string(&path).expect("read source file");
        let count: usize = needles
            .iter()
            .map(|needle| text.matches(needle).count())
            .sum();
        if count > 0 {
            sites.push((path, count));
        }
    }

    let total: usize = sites.iter().map(|(_, c)| c).sum();
    assert_eq!(
        total, 2,
        "expected exactly two `last_activity_at` renewal assignment sites in the whole crate \
         (SessionMachine::apply() and Fence::accept_sse's success path), found {total}: {sites:?}"
    );
}

/// CLAUDE-T8B: repeatedly calling the read-only methods
/// (`category`/`displayed_last_updated`/`blocking_turn`/
/// `blocking_tool_exists`) at many advancing future times, with no further
/// `apply()` calls, never changes the stored `last_activity_at` (ported
/// from
/// `spike_claude_invariants.py::test_reads_never_mutate_last_activity_at`).
#[test]
fn claude_t8b_pure_reads_never_mutate_last_activity_at() {
    let mut m = fresh_machine();
    let now = Instant::now();
    m.apply(ev(CanonicalEventKind::TurnStarted, 0), now);
    m.apply(ev(ordinary_tool("x"), 1), now);
    let snapshot = last_activity_at(&m);

    for future in [
        10,
        1_000,
        MAX_LIFETIME_MILLIS,
        MAX_LIFETIME_MILLIS * 3,
        i64::MAX / 2,
    ] {
        let t = ts(future);
        let _ = m.state.category(t);
        let _ = m.state.displayed_last_updated(t);
        let _ = m.state.blocking_turn(t);
        let _ = m.state.blocking_tool_exists(t);
        assert_eq!(
            last_activity_at(&m),
            snapshot,
            "a pure read must never mutate last_activity_at, at now={future}"
        );
    }
}

/// CLAUDE-T9: a duplicate/idempotent event (a repeated `ToolStarted` for an
/// already-open id with matching facts) still renews `last_activity_at`
/// (real pipeline evidence reaching `apply()`) but does not renew
/// `last_semantic_change_at`, and does not restart that tool's own lease
/// clock (ported from
/// `spike_claude_invariants.py::test_duplicate_event_renews_activity_not_semantic_change`).
#[test]
fn claude_t9_duplicate_event_renews_activity_not_semantic_change_or_tool_clock() {
    let mut m = fresh_machine();
    let now = Instant::now();
    m.apply(ev(CanonicalEventKind::TurnStarted, 0), now);
    let t1 = m.apply(ev(ordinary_tool("x"), 1), now); // genuine open: both fields -> 1
    assert!(t1.semantic_change);
    assert_eq!(last_activity_at(&m), ts(1));
    assert_eq!(m.state.last_semantic_change_at, ts(1));

    let t2 = m.apply(ev(ordinary_tool("x"), 50), now); // DUPLICATE: same id, matching facts
    assert!(
        !t2.semantic_change,
        "a matching duplicate ToolStarted is a semantic no-op"
    );
    assert_eq!(
        last_activity_at(&m),
        ts(50),
        "TARGET 9: still renews -- real evidence the pipeline is alive"
    );
    assert_eq!(
        m.state.last_semantic_change_at,
        ts(1),
        "TARGET 9: must NOT renew on a duplicate/idempotent event"
    );
    assert_eq!(
        open_tools(&m)[&ToolId::new("x")].started_at,
        ts(1),
        "the duplicate must not restart the tool's own lease clock either"
    );
}

/// T01c: the production counterpart to CLAUDE-T9 — CLAUDE-T9's own scenario
/// (a second `ToolStarted`/`PreToolUse` for an already-open id, identical
/// facts, `ReduceOutcome::unchanged()`), through the real `apply()` ->
/// publish path, proving all three of its claims: `last_activity_at` renews,
/// `last_semantic_change_at` does not, and the duplicated tool's *own* lease
/// clock (`started_at`) does not restart. The first two are corroborated
/// directly against `SessionState` (as this test's `_not_semantic_change_
/// or_tool_clock` sibling above already does for the machine-level claim);
/// what this test adds is the *published*-basis proof for the first claim,
/// through `LivenessBasis::category` alone (its fields are private, so this
/// is necessarily black-box) — isolated from the duplicated tool's own
/// clock by querying at a time past where *that* clock (proven unrenewed by
/// the direct assertion) would already have expired on its own, so `Running`
/// at that point cannot be explained by anything other than the turn's own
/// `last_activity_at` having renewed.
#[test]
fn claude_t9_production_counterpart_published_liveness_basis_is_renewed_by_a_duplicate_tool_start()
{
    let mut m = fresh_machine();
    let now = Instant::now();
    m.apply(ev(CanonicalEventKind::TurnStarted, 0), now);
    m.apply(ev(ordinary_tool("x"), 1), now); // genuine open: started_at = 1

    let renew_at = MAX_LIFETIME_MILLIS - 100; // still within the ORIGINAL t=0/t=1 lease
    let t2 = m.apply(ev(ordinary_tool("x"), renew_at), now); // DUPLICATE: same id, matching facts
    assert!(
        !t2.semantic_change,
        "a matching duplicate ToolStarted is a semantic no-op"
    );
    assert_eq!(
        m.state.last_semantic_change_at,
        ts(1),
        "CLAUDE-T9: must NOT renew on a duplicate/idempotent event"
    );
    assert_eq!(
        open_tools(&m)[&ToolId::new("x")].started_at,
        ts(1),
        "CLAUDE-T9: the duplicate must not restart the tool's own lease clock"
    );

    let projection = expect_snapshot(t2.publication);
    let AttentionState::Running { liveness, .. } = projection.attention else {
        panic!("expected Running, got {:?}", projection.attention);
    };

    // Past where "x"'s own (proven-unrenewed, still ts(1)) clock independently
    // expires, but within MAX_LIFETIME of the duplicate's own renew_at -- so
    // Running here can only be explained by last_activity_at (the turn's
    // broad lease) having renewed to renew_at, not by the tool.
    let query_at = ts(renew_at + MAX_LIFETIME_MILLIS - 50);
    assert!(
        query_at.epoch_millis() - 1 > MAX_LIFETIME_MILLIS,
        "sanity: query_at must be past \"x\"'s own unrenewed t=1 basis expiry"
    );
    assert_eq!(
        liveness.category(query_at),
        Category::Running,
        "the duplicate ToolStarted must have renewed last_activity_at in the PUBLISHED basis -- \
         \"x\"'s own clock is independently proven unrenewed above, so this can only be the \
         turn's last_activity_at"
    );
}

/// T01c acceptance, REVISED under containment
/// (`tasks/2026-09-14-invariant-rebuild/design.md`): the pre-rebuild
/// scenario this guarded — a closed turn leaving a residual, structurally
/// present orphan tool that an unrelated event's fresh publish could mask as
/// `Running` — is now impossible by construction: `TurnEnded` drops every
/// open tool, so there is no leftover tool left to masquerade, and (per the
/// module CONTRACT) `Phase::Running`'s lease is always genuinely renewed by
/// any event reaching `apply()` while actually Running, so a fresh publish
/// while Running is never a false positive. The residual, still-relevant
/// claim: once a session is genuinely `Idle`, an unrelated non-lifecycle
/// event (`ToolProgressed` for an id that was never open) must never cause
/// `attention()` to publish `Running` — `Idle` carries no lease to renew,
/// and only an explicit `TurnStarted`/`ToolStarted`/`OpenNow` reopens
/// `Running`.
#[test]
fn attention_does_not_publish_running_for_an_idle_session_touched_by_an_unrelated_event() {
    let mut m = fresh_machine();
    let now = Instant::now();
    m.apply(ev(CanonicalEventKind::TurnStarted, 0), now);
    m.apply(ev(ordinary_tool("orphan"), 1), now);
    m.apply(ev(turn_ended_ok(), 2), now); // containment drops "orphan"; the session is Idle

    let far_future = 2 + MAX_LIFETIME_MILLIS + 100;
    let t = m.apply(
        ev(
            CanonicalEventKind::ToolProgressed {
                id: ToolId::new("ghost"),
            },
            far_future,
        ),
        now,
    );
    let projection = expect_snapshot(t.publication);
    assert!(
        !matches!(projection.attention, AttentionState::Running { .. }),
        "an unrelated event must never resurrect a Running badge for an already-Idle \
         session -- got {:?}",
        projection.attention
    );
    assert_eq!(
        m.state.category(ts(far_future)),
        Category::Idle,
        "containment: the session is honestly Idle -- nothing was left to expire into Stale"
    );
}

/// GC-at-turn-boundary hygiene is gone entirely (`tasks/2026-09-14-
/// invariant-rebuild/design.md`: "GC-at-turn-boundary hygiene is
/// unnecessary — tools are dropped structurally"). A session with an
/// orphaned, already-expired `open_tools` entry that never sees another
/// turn-boundary event still self-corrects via time-based expiry alone —
/// `category()`/`blocking_tool_exists()` read it correctly as non-blocking
/// regardless of whether anything ever physically removed the entry. This
/// still holds under containment: the entry is only ever removed by an
/// actual Idle transition (structural drop), never by a separate GC pass.
#[test]
fn no_gc_needed_orphaned_tool_self_corrects_via_time_based_expiry_alone() {
    let mut m = fresh_machine();
    let now = Instant::now();
    m.apply(ev(CanonicalEventKind::TurnStarted, 0), now);
    m.apply(ev(ordinary_tool("orphan"), 1), now);
    // A semantic no-op event that is NOT a turn boundary -- confirms nothing
    // removes "orphan" from this. It still renews last_activity_at (any
    // accepted event does), so the turn's own lease basis is 2, not 1 --
    // far_future below is computed from that later basis, not the tool's
    // started_at.
    m.apply(ev(tool_finished("never_opened"), 2), now);

    let far_future = ts(2 + MAX_LIFETIME_MILLIS + 1);
    assert!(
        open_tools(&m).contains_key(&ToolId::new("orphan")),
        "nothing but an Idle transition removes an open tool under containment"
    );
    assert_eq!(
        m.state.category(far_future),
        Category::Stale,
        "self-corrects to Stale via time-based expiry alone, with no GC pass involved"
    );
    assert!(!m.state.blocking_tool_exists(far_future));
}

/// Per-session timeout (`tasks/2026-09-10-liveness-lease/PLAN.md` follow-up:
/// "OpenCode trusts its SSE stream, Claude does not"): a session admitted
/// with `max_lifetime_millis: None` (a trusted persistent transport) never
/// expires its lease on time alone -- `category()` stays `Running` for as
/// long as a turn or tool stays open, at any query time, however far in the
/// future. Contrast with `claude_scn1_orphaned_tool_ages_to_stale_then_
/// healthy_turn_still_reaches_idle` above, which exercises the same shape
/// with `Some(MAX_LIFETIME_MILLIS)` and does expire.
#[test]
fn no_timeout_session_never_goes_stale() {
    let mut m = SessionMachine::new(key(), Descriptor::default(), ts(0), None);
    let now = Instant::now();
    m.apply(ev(CanonicalEventKind::TurnStarted, 0), now);
    m.apply(ev(ordinary_tool("long_running"), 1), now);

    let far_future = ts(1 + MAX_LIFETIME_MILLIS * 100);
    assert_eq!(
        m.state.category(far_future),
        Category::Running,
        "a None max_lifetime_millis must never expire the lease on time alone"
    );
    assert!(m.state.blocking_turn(far_future));
    assert!(m.state.blocking_tool_exists(far_future));
}

// ---------------------------------------------------------------------------
// Containment (`tasks/2026-09-14-invariant-rebuild/design.md`): open_tools
// can only exist inside Phase::Running. These tests exercise the invariant
// directly, beyond the individual reducer tests above that already cover its
// consequences for TurnEnded/TurnStarted/ClosedNow.
// ---------------------------------------------------------------------------

/// TurnEnded drops every open tool by construction, regardless of how many
/// are open — not just the single-tool cases covered elsewhere.
#[test]
fn containment_turn_ended_drops_all_tools() {
    let mut m = fresh_machine();
    let now = Instant::now();

    m.apply(ev(CanonicalEventKind::TurnStarted, 0), now);
    m.apply(ev(ordinary_tool("a"), 1), now);
    m.apply(ev(ordinary_tool("b"), 2), now);
    assert_eq!(open_tools(&m).len(), 2);

    let t = m.apply(ev(turn_ended_ok(), 3), now);
    assert!(
        matches!(m.state.phase, Phase::Idle { .. }),
        "TurnEnded must transition to Idle, dropping both tools"
    );
    let p = expect_snapshot(t.publication);
    assert!(matches!(p.attention, AttentionState::Idle { .. }));
}

/// A second TurnStarted while already Running replaces the Running variant
/// wholesale, dropping every tool the prior turn had open (design D5).
#[test]
fn containment_turn_started_drops_prior_tools() {
    let mut m = fresh_machine();
    let now = Instant::now();

    m.apply(ev(CanonicalEventKind::TurnStarted, 0), now);
    m.apply(ev(ordinary_tool("a"), 1), now);
    assert!(open_tools(&m).contains_key(&ToolId::new("a")));

    m.apply(ev(CanonicalEventKind::TurnStarted, 2), now);
    assert!(
        matches!(m.state.phase, Phase::Running { .. }),
        "the new turn is open"
    );
    assert!(
        open_tools(&m).is_empty(),
        "the second TurnStarted must drop tool a from the prior turn"
    );
}

/// A tool starting with no preceding TurnStarted implicitly opens Running —
/// a tool's arrival is itself evidence of an in-progress turn (design D4).
#[test]
fn tool_started_in_idle_creates_running() {
    let mut m = fresh_machine();
    let now = Instant::now();
    assert!(matches!(m.state.phase, Phase::Idle { .. }));

    let t = m.apply(ev(ordinary_tool("a"), 5), now);
    assert!(t.semantic_change);
    assert!(matches!(m.state.phase, Phase::Running { .. }));
    assert!(open_tools(&m).contains_key(&ToolId::new("a")));
    let p = expect_snapshot(t.publication);
    assert!(matches!(
        p.attention,
        AttentionState::Running { turn_started, .. } if turn_started == ts(5)
    ));
}

/// `SessionObserved(ClosedNow)` drops open tools by construction, same as
/// `TurnEnded` — containment doesn't distinguish which event closed the
/// turn.
#[test]
fn closed_now_drops_tools() {
    let mut m = fresh_machine();
    let now = Instant::now();

    m.apply(ev(CanonicalEventKind::TurnStarted, 0), now);
    m.apply(ev(ordinary_tool("a"), 1), now);
    assert!(open_tools(&m).contains_key(&ToolId::new("a")));

    let t = m.apply(
        no_op_observation(
            2,
            ObservedTurn::ClosedNow {
                status_since: ts(2),
                outcome: Some(TurnOutcome::Succeeded),
                attention: None,
            },
        ),
        now,
    );
    assert!(
        matches!(m.state.phase, Phase::Idle { .. }),
        "ClosedNow must transition to Idle, dropping tool a"
    );
    let p = expect_snapshot(t.publication);
    assert!(matches!(p.attention, AttentionState::Idle { .. }));
}

/// Advisor-review finding: a wait correlated to a tool survives past
/// containment dropping that tool unless `on_turn_ended` clears it too.
/// Without the fix, `attention()` checks `active_human_wait` before phase,
/// so the session would show `NeedsYou` forever — no future event can ever
/// resolve a wait whose `related_tool` no longer exists anywhere.
#[test]
fn containment_clears_correlated_wait_on_turn_end() {
    let mut m = fresh_machine();
    let now = Instant::now();
    let id = ToolId::new("q");

    m.apply(ev(CanonicalEventKind::TurnStarted, 0), now);
    let t0 = m.apply(
        ev(
            CanonicalEventKind::ToolStarted {
                id: id.clone(),
                behavior: ToolBehavior::RequiresHumanInput(NeedsKind::Question),
                action: None,
                file: None,
            },
            1,
        ),
        now,
    );
    let p0 = expect_snapshot(t0.publication);
    assert!(
        matches!(p0.attention, AttentionState::NeedsYou { .. }),
        "sanity: the correlated wait is active before TurnEnded"
    );

    let t = m.apply(ev(turn_ended_ok(), 2), now);
    assert_eq!(
        m.state.active_human_wait, None,
        "containment: TurnEnded must clear a wait correlated to a tool it just dropped"
    );
    assert!(matches!(m.state.phase, Phase::Idle { .. }));
    let p = expect_snapshot(t.publication);
    assert!(
        matches!(p.attention, AttentionState::Idle { .. }),
        "must not be stuck showing NeedsYou for a tool that no longer exists -- got {:?}",
        p.attention
    );
}

/// The `ClosedNow` variant of the same advisor-review finding: an observed
/// terminal must clear a correlated wait too, not just `TurnEnded`.
#[test]
fn closed_now_clears_waits() {
    let mut m = fresh_machine();
    let now = Instant::now();
    let id = ToolId::new("q");

    m.apply(ev(CanonicalEventKind::TurnStarted, 0), now);
    m.apply(
        ev(
            CanonicalEventKind::ToolStarted {
                id: id.clone(),
                behavior: ToolBehavior::RequiresHumanInput(NeedsKind::Question),
                action: None,
                file: None,
            },
            1,
        ),
        now,
    );

    let t = m.apply(
        no_op_observation(
            2,
            ObservedTurn::ClosedNow {
                status_since: ts(2),
                outcome: Some(TurnOutcome::Succeeded),
                attention: None,
            },
        ),
        now,
    );
    assert_eq!(
        m.state.active_human_wait, None,
        "containment: ClosedNow must clear a wait correlated to a tool it just dropped"
    );
    assert!(matches!(m.state.phase, Phase::Idle { .. }));
    let p = expect_snapshot(t.publication);
    assert!(
        matches!(p.attention, AttentionState::Idle { .. }),
        "must not be stuck showing NeedsYou for a tool that no longer exists -- got {:?}",
        p.attention
    );
}

/// The `on_turn_started` (D5 replace) variant of the same advisor-review
/// finding: a second `TurnStarted` while `Running` drops every tool from the
/// prior turn -- a wait correlated to one of those tools must be cleared
/// too, not just an uncorrelated one, or `attention()` would report
/// `NeedsYou` for a tool that no longer exists anywhere, right on top of the
/// brand new turn that just opened.
#[test]
fn containment_turn_started_clears_correlated_wait() {
    let mut m = fresh_machine();
    let now = Instant::now();
    let id = ToolId::new("q");

    m.apply(ev(CanonicalEventKind::TurnStarted, 0), now);
    let t0 = m.apply(
        ev(
            CanonicalEventKind::ToolStarted {
                id: id.clone(),
                behavior: ToolBehavior::RequiresHumanInput(NeedsKind::Question),
                action: None,
                file: None,
            },
            1,
        ),
        now,
    );
    let p0 = expect_snapshot(t0.publication);
    assert!(
        matches!(p0.attention, AttentionState::NeedsYou { .. }),
        "sanity: the correlated wait is active before the second TurnStarted"
    );

    let t = m.apply(ev(CanonicalEventKind::TurnStarted, 2), now);
    assert_eq!(
        m.state.active_human_wait, None,
        "containment: the second TurnStarted must clear a wait correlated to a tool it just dropped"
    );
    let p = expect_snapshot(t.publication);
    assert!(
        matches!(p.attention, AttentionState::Running { .. }),
        "the new turn is open and must not be masked by NeedsYou for a dropped tool -- got {:?}",
        p.attention
    );
}

// --- verdict containment: Phase::Running cannot carry a verdict ---

#[test]
fn turn_started_drops_verdict_by_construction() {
    let mut m = fresh_machine();
    let now = Instant::now();
    m.apply(ev(CanonicalEventKind::TurnStarted, 0), now);
    m.apply(
        ev(
            CanonicalEventKind::TurnEnded {
                outcome: None,
                attention: Some(NeedsKind::Question),
                text: None,
            },
            1000,
        ),
        now,
    );
    assert!(verdict(&m).is_some());

    m.apply(ev(CanonicalEventKind::TurnStarted, 2000), now);
    assert_eq!(
        verdict(&m),
        None,
        "Phase::Running cannot carry a verdict (containment)"
    );
}

#[test]
fn implicit_tool_started_open_drops_verdict_by_construction() {
    let mut m = fresh_machine();
    let now = Instant::now();
    m.apply(ev(CanonicalEventKind::TurnStarted, 0), now);
    m.apply(
        ev(
            CanonicalEventKind::TurnEnded {
                outcome: None,
                attention: Some(NeedsKind::Question),
                text: None,
            },
            1000,
        ),
        now,
    );
    assert!(matches!(m.state.phase, Phase::Idle { .. }));
    assert!(verdict(&m).is_some());

    m.apply(ev(ordinary_tool("t1"), 2000), now);
    assert_eq!(
        verdict(&m),
        None,
        "implicit Idle→Running via ToolStarted: Phase::Running cannot carry a verdict"
    );
}

#[test]
fn observed_open_now_drops_verdict_by_construction() {
    let mut m = fresh_machine();
    let now = Instant::now();
    m.apply(ev(CanonicalEventKind::TurnStarted, 0), now);
    m.apply(
        ev(
            CanonicalEventKind::TurnEnded {
                outcome: None,
                attention: Some(NeedsKind::Question),
                text: None,
            },
            1000,
        ),
        now,
    );
    assert!(verdict(&m).is_some());

    m.apply(
        observation(
            2000,
            CanonicalEventKind::SessionObserved {
                source_updated_at: ts(2000),
                descriptor: DescriptorObservation {
                    wire_title: ObservedField::Keep,
                },
                turn: ObservedTurn::OpenNow {
                    observed_open_at: ts(2000),
                },
                content: ContentObservation {
                    last_user_prompt: ObservedField::Keep,
                    final_assistant_text: ObservedField::Keep,
                },
            },
        ),
        now,
    );
    assert_eq!(
        verdict(&m),
        None,
        "observed OpenNow: Phase::Running cannot carry a verdict"
    );
}

// --- Implicit Idle→Running clears prior-turn wait ---

#[test]
fn implicit_tool_started_open_clears_prior_turn_wait() {
    let mut m = fresh_machine();
    let now = Instant::now();
    // Complete a turn, then set an uncorrelated wait while Idle.
    m.apply(ev(CanonicalEventKind::TurnStarted, 0), now);
    m.apply(
        ev(
            CanonicalEventKind::TurnEnded {
                outcome: None,
                attention: None,
                text: None,
            },
            1000,
        ),
        now,
    );
    m.apply(
        ev(
            CanonicalEventKind::HumanAttentionRequested {
                kind: NeedsKind::Nudge,
                related_tool: None,
                text: None,
                detail: AttentionDetail::Primary,
            },
            2000,
        ),
        now,
    );
    assert!(m.state.active_human_wait.is_some(), "sanity: wait is set");

    // A tool arriving while Idle opens a new turn — the prior-turn wait
    // is stale and must be cleared.
    let t = m.apply(ev(ordinary_tool("t1"), 3000), now);
    assert!(
        m.state.active_human_wait.is_none(),
        "implicit Idle→Running via ToolStarted must clear the prior-turn wait"
    );
    let p = expect_snapshot(t.publication);
    assert!(
        matches!(p.attention, AttentionState::Running { .. }),
        "the implicit turn is running, not masked by the stale wait -- got {:?}",
        p.attention
    );
}

// --- Fallback wait vs turn verdict precedence ---

#[test]
fn fallback_nudge_does_not_override_terminal_question() {
    let mut m = fresh_machine();
    let now = Instant::now();
    m.apply(ev(CanonicalEventKind::TurnStarted, 0), now);
    m.apply(
        ev(
            CanonicalEventKind::TurnEnded {
                outcome: None,
                attention: Some(NeedsKind::Question),
                text: None,
            },
            1000,
        ),
        now,
    );
    let p_before = expect_snapshot(
        m.apply(
            ev(
                CanonicalEventKind::HumanAttentionRequested {
                    kind: NeedsKind::Nudge,
                    related_tool: None,
                    text: None,
                    detail: AttentionDetail::Fallback,
                },
                61000,
            ),
            now,
        )
        .publication,
    );
    assert!(
        matches!(
            p_before.attention,
            AttentionState::NeedsYou {
                kind: NeedsKind::Question,
                turn_ended,
                ..
            } if turn_ended == ts(1000)
        ),
        "Fallback Nudge must not downgrade a terminal Question or restart its clock -- got {:?}",
        p_before.attention
    );
    assert!(
        m.state.active_human_wait.is_none(),
        "the Fallback Nudge must not have set a wait"
    );
}

#[test]
fn fallback_nudge_does_not_override_terminal_nudge() {
    let mut m = fresh_machine();
    let now = Instant::now();
    m.apply(ev(CanonicalEventKind::TurnStarted, 0), now);
    m.apply(
        ev(
            CanonicalEventKind::TurnEnded {
                outcome: None,
                attention: Some(NeedsKind::Nudge),
                text: None,
            },
            1000,
        ),
        now,
    );

    let t = m.apply(
        ev(
            CanonicalEventKind::HumanAttentionRequested {
                kind: NeedsKind::Nudge,
                related_tool: None,
                text: None,
                detail: AttentionDetail::Fallback,
            },
            61000,
        ),
        now,
    );
    let p = expect_snapshot(t.publication);
    assert!(
        matches!(
            p.attention,
            AttentionState::NeedsYou {
                kind: NeedsKind::Nudge,
                turn_ended,
                ..
            } if turn_ended == ts(1000)
        ),
        "equal-rank Fallback Nudge must not restart the terminal Nudge's clock -- got {:?}",
        p.attention
    );
}

#[test]
fn fallback_question_upgrades_terminal_nudge() {
    let mut m = fresh_machine();
    let now = Instant::now();
    m.apply(ev(CanonicalEventKind::TurnStarted, 0), now);
    m.apply(
        ev(
            CanonicalEventKind::TurnEnded {
                outcome: None,
                attention: Some(NeedsKind::Nudge),
                text: None,
            },
            1000,
        ),
        now,
    );

    let t = m.apply(
        ev(
            CanonicalEventKind::HumanAttentionRequested {
                kind: NeedsKind::Question,
                related_tool: None,
                text: None,
                detail: AttentionDetail::Fallback,
            },
            61000,
        ),
        now,
    );
    let p = expect_snapshot(t.publication);
    assert!(
        matches!(
            p.attention,
            AttentionState::NeedsYou {
                kind: NeedsKind::Question,
                ..
            }
        ),
        "stronger Fallback Question must upgrade a terminal Nudge -- got {:?}",
        p.attention
    );
    assert!(m.state.active_human_wait.is_some());
}

#[test]
fn primary_uncorrelated_nudge_overrides_terminal_question() {
    let mut m = fresh_machine();
    let now = Instant::now();
    m.apply(ev(CanonicalEventKind::TurnStarted, 0), now);
    m.apply(
        ev(
            CanonicalEventKind::TurnEnded {
                outcome: None,
                attention: Some(NeedsKind::Question),
                text: None,
            },
            1000,
        ),
        now,
    );

    let t = m.apply(
        ev(
            CanonicalEventKind::HumanAttentionRequested {
                kind: NeedsKind::Nudge,
                related_tool: None,
                text: None,
                detail: AttentionDetail::Primary,
            },
            61000,
        ),
        now,
    );
    let p = expect_snapshot(t.publication);
    assert!(
        matches!(
            p.attention,
            AttentionState::NeedsYou {
                kind: NeedsKind::Nudge,
                ..
            }
        ),
        "a Primary uncorrelated wait is a live prompt and must override any terminal -- got {:?}",
        p.attention
    );
}

/// `tasks/2026-09-16-session-metadata/design.md` rule 1: the reducer arm
/// writes only title/model/usage and never touches attention/`Phase` — a
/// `SessionMetadataUpdated` arriving mid-turn must not move the turn's own
/// `turn_started` basis or its `Running` badge.
#[test]
fn session_metadata_updated_sets_facts_without_touching_attention_or_phase() {
    let mut m = fresh_machine();
    let now = Instant::now();
    m.apply(ev(CanonicalEventKind::TurnStarted, 0), now);

    let usage = Usage {
        input_tokens: 100,
        output_tokens: 20,
        cache_read_tokens: 5,
        cache_creation_tokens: 1,
        reasoning_tokens: 0,
    };
    let t = m.apply(
        ev(
            CanonicalEventKind::SessionMetadataUpdated {
                source_updated_at: None,
                title: ObservedField::Set("My Session".to_string()),
                model: ObservedField::Set("claude-opus".to_string()),
                usage: ObservedField::Set(usage),
            },
            5,
        ),
        now,
    );
    assert!(t.semantic_change);
    let p = expect_snapshot(t.publication);
    assert_eq!(p.wire_title.as_deref(), Some("My Session"));
    assert_eq!(p.model.as_deref(), Some("claude-opus"));
    assert_eq!(p.usage, Some(usage));
    assert_eq!(
        p.freshness_at,
        ts(0),
        "transcript-style metadata with no source activity must not use receipt time"
    );
    match p.attention {
        AttentionState::Running { turn_started, .. } => {
            assert_eq!(
                turn_started,
                ts(0),
                "the turn's own basis must not move on a metadata update"
            );
        }
        other => panic!("expected the turn to still be Running, got {other:?}"),
    }
}

/// `Keep` on every field is a no-op; `Clear` removes a previously set fact
/// without disturbing the others.
#[test]
fn session_metadata_updated_keep_preserves_and_clear_removes() {
    let mut m = fresh_machine();
    let now = Instant::now();
    let usage = Usage {
        input_tokens: 1,
        output_tokens: 2,
        cache_read_tokens: 0,
        cache_creation_tokens: 0,
        reasoning_tokens: 0,
    };
    m.apply(
        ev(
            CanonicalEventKind::SessionMetadataUpdated {
                source_updated_at: None,
                title: ObservedField::Set("title".to_string()),
                model: ObservedField::Set("model-a".to_string()),
                usage: ObservedField::Set(usage),
            },
            0,
        ),
        now,
    );

    let t2 = m.apply(
        ev(
            CanonicalEventKind::SessionMetadataUpdated {
                source_updated_at: None,
                title: ObservedField::Keep,
                model: ObservedField::Clear,
                usage: ObservedField::Keep,
            },
            1,
        ),
        now,
    );
    assert!(t2.semantic_change, "clearing model is a real change");
    let p2 = expect_snapshot(t2.publication);
    assert_eq!(
        p2.wire_title.as_deref(),
        Some("title"),
        "Keep must preserve"
    );
    assert_eq!(p2.model, None, "Clear must remove");
    assert_eq!(p2.usage, Some(usage), "Keep must preserve");

    let t3 = m.apply(
        ev(
            CanonicalEventKind::SessionMetadataUpdated {
                source_updated_at: None,
                title: ObservedField::Keep,
                model: ObservedField::Keep,
                usage: ObservedField::Keep,
            },
            2,
        ),
        now,
    );
    assert!(
        !t3.semantic_change,
        "an all-Keep update is a semantic no-op"
    );
}

/// Design rule 2: a `SessionMetadataUpdated` `ExternalObservation` that
/// establishes no fact (all `Keep`) must not renew the activity lease or
/// advance window freshness without explicit source activity evidence. This is
/// the exact scenario rule 2 exists to stop: a transcript re-read on a
/// session nobody is running anymore must not hand it a fresh
/// `MAX_LIFETIME` extension off stale bytes.
#[test]
fn session_metadata_observation_that_changes_nothing_does_not_renew_lease() {
    let mut m = fresh_machine();
    let now = Instant::now();
    let t1 = m.apply(ev(CanonicalEventKind::TurnStarted, 0), now);
    assert_eq!(last_activity_at(&m), ts(0));

    let far_future = MAX_LIFETIME_MILLIS + 1000;
    let t2 = m.apply(
        observation(
            far_future,
            CanonicalEventKind::SessionMetadataUpdated {
                source_updated_at: None,
                title: ObservedField::Keep,
                model: ObservedField::Keep,
                usage: ObservedField::Keep,
            },
        ),
        now,
    );

    assert!(
        !t2.activity_advanced,
        "a no-op ExternalObservation must not advance activity"
    );
    assert!(!t2.semantic_change);
    assert_eq!(
        m.state.freshness_at,
        ts(0),
        "receipt time must not become freshness for an un-timestamped metadata observation"
    );
    assert_eq!(
        t2.activity_revision, t1.activity_revision,
        "activity_revision must not move on a non-advancing observation"
    );
    assert_eq!(
        last_activity_at(&m),
        ts(0),
        "TARGET rule 2: the lease must not renew off a metadata re-observation \
         that established no fact"
    );
    // This observation establishes no fact and evidences no source activity,
    // so it is now entirely silent: pre-T18 its receipt time advanced window
    // freshness and republished the session on every transcript re-read. The
    // "must not manufacture a machine-time demotion" hazard that guard
    // covered is gone by construction once nothing is published at all.
    assert!(
        matches!(t2.publication, Publication::Silent),
        "an observation with no fact and no source activity must publish nothing"
    );

    // A real, later wall-clock query (mirroring shell::reclassify) still
    // correctly reads the session as stale -- rule 2 stops the metadata
    // event from *manufacturing* freshness, it does not hide real staleness
    // from render-time.
    assert_eq!(
        m.state.category(ts(far_future)),
        Category::Stale,
        "the underlying lease must still be honestly expired for a real, later query"
    );
}

/// The narrowing in rule 2 is conditional, not blanket: an `ExternalObservation`
/// that DOES establish a fact still renews the lease exactly like any other
/// accepted event.
#[test]
fn session_metadata_observation_with_semantic_change_still_renews_lease() {
    let mut m = fresh_machine();
    let now = Instant::now();
    m.apply(ev(CanonicalEventKind::TurnStarted, 0), now);

    let t2 = m.apply(
        observation(
            100,
            CanonicalEventKind::SessionMetadataUpdated {
                source_updated_at: None,
                title: ObservedField::Keep,
                model: ObservedField::Set("claude-opus".to_string()),
                usage: ObservedField::Keep,
            },
        ),
        now,
    );
    assert!(t2.semantic_change);
    assert!(t2.activity_advanced);
    assert_eq!(last_activity_at(&m), ts(100));
}

/// T18 acceptance 2: `observed_at` keeps its meaning. One metadata
/// observation carries two independent time facts and each keeps its own
/// authority — window freshness follows the source's activity time
/// (`client.md` R1.4's `SessionInfo.time.updated`), while the liveness lease
/// and eligibility keep reading the envelope's receipt instant. Neither
/// substitutes for the other, and a companion with no source activity
/// evidence moves neither.
#[test]
fn metadata_observation_freshness_follows_source_time_while_lease_follows_receipt() {
    let mut m = fresh_machine();
    let now = Instant::now();
    m.apply(ev(CanonicalEventKind::TurnStarted, 0), now);

    // Receipt 999, source activity 10 — deliberately far apart so a
    // substitution either way is unmistakable.
    let observed = m.apply(
        observation(
            999,
            CanonicalEventKind::SessionMetadataUpdated {
                source_updated_at: Some(ts(10)),
                title: ObservedField::Set("My Session".to_string()),
                model: ObservedField::Keep,
                usage: ObservedField::Keep,
            },
        ),
        now,
    );
    let p = expect_snapshot(observed.publication);
    assert_eq!(
        p.wire_title.as_deref(),
        Some("My Session"),
        "the metadata facts still land"
    );
    assert_eq!(
        p.freshness_at,
        ts(10),
        "window freshness reports the source's activity time, not receipt 999"
    );
    assert_eq!(
        last_activity_at(&m),
        ts(999),
        "the liveness lease still reads the envelope's receipt instant"
    );

    // A companion that evidences no activity time leaves freshness exactly
    // where the previous observation put it, and publishes nothing.
    let later = MAX_LIFETIME_MILLIS + 9000;
    let silent = m.apply(
        observation(
            later,
            CanonicalEventKind::SessionMetadataUpdated {
                source_updated_at: None,
                title: ObservedField::Keep,
                model: ObservedField::Keep,
                usage: ObservedField::Keep,
            },
        ),
        now,
    );
    assert!(matches!(silent.publication, Publication::Silent));
    assert_eq!(m.state.freshness_at, ts(10));
    assert_eq!(last_activity_at(&m), ts(999));
}

/// Same claim as the sibling test above (rule 2's narrowing is conditional,
/// not blanket), but with `SessionObserved` as the vehicle instead of
/// `SessionMetadataUpdated` — the event opencode's production adapter
/// actually emits as an `ExternalObservation`. The mechanism both tests
/// exercise is cause-level (`activity_advanced`, gated on `EventCause`/
/// `semantic_change` alone, never on which `CanonicalEventKind` carried
/// them), so this is a regression guard for that emitting path specifically,
/// not a claim that the mechanism itself differs per event kind.
#[test]
fn session_observed_with_semantic_change_still_renews_lease() {
    let mut m = fresh_machine();
    let now = Instant::now();
    m.apply(ev(CanonicalEventKind::TurnStarted, 0), now);

    let t2 = m.apply(
        observation(
            100,
            CanonicalEventKind::SessionObserved {
                source_updated_at: ts(100),
                descriptor: DescriptorObservation {
                    wire_title: ObservedField::Set("opencode title".to_string()),
                },
                turn: ObservedTurn::NoTurnFact,
                content: ContentObservation {
                    last_user_prompt: ObservedField::Keep,
                    final_assistant_text: ObservedField::Keep,
                },
            },
        ),
        now,
    );
    assert!(t2.semantic_change);
    assert!(t2.activity_advanced);
    assert_eq!(last_activity_at(&m), ts(100));
}

#[test]
fn interrupted_turn_then_fallback_nudge_sets_needs_you() {
    let mut m = fresh_machine();
    let now = Instant::now();
    // Turn starts but never ends (interrupted, no Stop).
    m.apply(ev(CanonicalEventKind::TurnStarted, 0), now);
    // TurnStarted dropped the verdict (containment), so there's nothing to guard.
    assert_eq!(verdict(&m), None);

    // Simulate the idle_prompt arriving while still Running.
    let t = m.apply(
        ev(
            CanonicalEventKind::HumanAttentionRequested {
                kind: NeedsKind::Nudge,
                related_tool: None,
                text: None,
                detail: AttentionDetail::Fallback,
            },
            61000,
        ),
        now,
    );
    let p = expect_snapshot(t.publication);
    assert!(
        matches!(
            p.attention,
            AttentionState::NeedsYou {
                kind: NeedsKind::Nudge,
                ..
            }
        ),
        "no terminal → Fallback Nudge must set NeedsYou for an interrupted turn -- got {:?}",
        p.attention
    );
}

/// Invariant 2 (T05): an event stamped with an older `turn_epoch` than the
/// session's current one is rejected outright at `apply` -- not applied and
/// left to self-correct on the next real event. Turn 1 opens and closes at
/// epoch 1; turn 2 opens at epoch 2. A `HumanAttentionRequested` genuinely
/// from turn 1 but delivered after turn 2 already started (the reordering
/// `evidence/T02-epoch-and-seam.md` confirms is reachable through both
/// adapters' un-seq-gated lanes) must not contaminate turn 2's state.
#[test]
fn stale_turn_epoch_is_rejected_at_ingress() {
    let mut m = fresh_machine();
    let now = Instant::now();

    m.apply(ev_epoch(CanonicalEventKind::TurnStarted, 0, 1), now);
    m.apply(
        ev_epoch(
            CanonicalEventKind::TurnEnded {
                outcome: Some(TurnOutcome::Succeeded),
                attention: None,
                text: None,
            },
            10,
            1,
        ),
        now,
    );
    m.apply(ev_epoch(CanonicalEventKind::TurnStarted, 20, 2), now);
    let revision_before = m.state.activity_revision;

    let stale = m.apply(
        ev_epoch(
            CanonicalEventKind::HumanAttentionRequested {
                kind: NeedsKind::Permission,
                related_tool: None,
                text: None,
                detail: AttentionDetail::Primary,
            },
            5,
            1,
        ),
        now,
    );

    assert_eq!(stale.diagnostic, Some(Diagnostic::StaleTurnEpoch));
    assert!(
        !stale.semantic_change,
        "a stale-epoch event must not change state"
    );
    assert!(
        !stale.activity_advanced,
        "a stale-epoch event must not advance activity"
    );
    assert_eq!(stale.publication, Publication::Silent);
    assert_eq!(m.state.activity_revision, revision_before);
    assert_eq!(
        m.state.current_turn_epoch, 2,
        "the recorded epoch must not move toward a rejected event's stamp"
    );
    assert!(
        m.state.active_human_wait.is_none(),
        "turn 1's stale permission request must not open a wait in turn 2"
    );

    // No false positives: a same-epoch event still applies normally.
    let same_epoch = m.apply(
        ev_epoch(
            CanonicalEventKind::HumanAttentionRequested {
                kind: NeedsKind::Permission,
                related_tool: None,
                text: None,
                detail: AttentionDetail::Primary,
            },
            21,
            2,
        ),
        now,
    );
    assert_eq!(same_epoch.diagnostic, None);
    assert!(same_epoch.semantic_change);
    assert!(m.state.active_human_wait.is_some());
}

/// T19: the second `NeedsYou` producer — a closed turn's terminal verdict —
/// carries the same machine basis as the live-wait producer, and because
/// nothing is open that basis never categorizes it live. That asymmetry is
/// what lets `shell::reclassify`'s `W` arm keep a live wait visible while
/// still demoting a historical badge.
#[test]
fn closed_verdict_needs_you_carries_a_non_live_basis() {
    let now = Instant::now();
    let mut m = fresh_machine();
    m.apply(ev(CanonicalEventKind::TurnStarted, 0), now);
    let ended = m.apply(
        ev(
            CanonicalEventKind::TurnEnded {
                outcome: Some(TurnOutcome::Succeeded),
                attention: Some(NeedsKind::Nudge),
                text: None,
            },
            5,
        ),
        now,
    );
    let p = expect_snapshot(ended.publication);
    let AttentionState::NeedsYou {
        kind,
        turn_ended,
        liveness,
    } = p.attention
    else {
        panic!("expected a verdict needs-you badge, got {:?}", p.attention);
    };
    assert_eq!(kind, NeedsKind::Nudge);
    assert_eq!(turn_ended, ts(5));
    assert_ne!(
        liveness.category(ts(5)),
        Category::Running,
        "a closed verdict must never carry a live basis"
    );
    assert_ne!(
        liveness.category(ts(MAX_LIFETIME_MILLIS * 100)),
        Category::Running,
        "and no later frame may make it live: a fixed basis never returns to Running"
    );
}
