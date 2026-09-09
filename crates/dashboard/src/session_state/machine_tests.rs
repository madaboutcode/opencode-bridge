//! Reducer tests — design §11.2. Every required scenario from that section
//! has a test here (see each test's doc comment for which scenario it
//! covers); a few scenarios are split across more than one `#[test]` for
//! "one test, one thing" clarity.

use std::time::Instant;

use super::*;
use crate::snapshot::{AttentionState, NeedsKind, Timestamp};

fn key() -> SessionKey {
    SessionKey::new(1)
}

fn ts(ms: i64) -> Timestamp {
    Timestamp::from_epoch_millis(ms)
}

fn fresh_machine() -> SessionMachine {
    SessionMachine::new(key(), Descriptor::default(), ts(0))
}

fn ev(kind: CanonicalEventKind, at: i64) -> CanonicalEvent {
    CanonicalEvent {
        target: key(),
        observed_at: ts(at),
        cause: EventCause::ExternalEvent,
        kind,
    }
}

fn observation(at: i64, kind: CanonicalEventKind) -> CanonicalEvent {
    CanonicalEvent {
        target: key(),
        observed_at: ts(at),
        cause: EventCause::ExternalObservation,
        kind,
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

/// Scenario 1: parallel tools a/b — terminal a leaves b open and Running;
/// a whole-turn terminal closes neither.
#[test]
fn parallel_tools_independent_terminals_and_whole_turn_terminal_closes_neither() {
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
        matches!(p2.attention, AttentionState::Running { .. }),
        "a whole-turn terminal must not close the still-open tool b"
    );

    // b's own terminal now closes it, and nothing remains open.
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
/// lifecycle without closing an open tool.
#[test]
fn turn_started_retires_uncorrelated_wait_without_closing_tools() {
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
        "the uncorrelated wait must be retired, and tool x is still open"
    );
}

/// Scenario 4b: TurnEnded retires an uncorrelated wait without closing an
/// open tool.
#[test]
fn turn_ended_retires_uncorrelated_wait_without_closing_tools() {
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
        matches!(p.attention, AttentionState::Running { .. }),
        "the uncorrelated wait must be retired, and tool x is still open"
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
    assert_eq!(
        p.attention,
        AttentionState::NeedsYou {
            kind: NeedsKind::Permission,
            turn_ended: ts(3)
        }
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
    // the later observation's timestamp (t=10).
    let t2 = m.apply(ev(ordinary_tool("x"), 11), now);
    let p2 = expect_snapshot(t2.publication);
    assert_eq!(
        p2.attention,
        AttentionState::Running {
            turn_started: ts(5)
        }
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

/// Scenario 7b: an observed terminal closes only the turn, leaving any open
/// tool untouched.
#[test]
fn observed_terminal_closes_only_the_turn() {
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
        matches!(p.attention, AttentionState::Running { .. }),
        "tool z must still be open"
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

    let unknown = m.apply(
        ev(
            CanonicalEventKind::ToolProgressed {
                id: ToolId::new("ghost"),
            },
            2,
        ),
        now,
    );
    assert!(!unknown.semantic_change);
    assert_eq!(unknown.diagnostic, None);
}
