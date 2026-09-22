use super::*;
use crate::health::{ClaudeState, HealthSnapshot, OmpState, OpencodeState};
use crate::json_stream::comparable::build_snapshot_core;
use crate::json_stream::dto::SessionState;
use crate::naming::{LiveSession, NamingClaimMap};
use crate::snapshot::{HarnessKind, NeedsKind, ObservationStatus, ProjectId, SessionId};
use std::path::PathBuf;
use std::time::Duration;

fn snap(last_updated_ms: i64, attention: AttentionState) -> SessionSnapshot {
    SessionSnapshot {
        session_id: SessionId::new(HarnessKind("test"), "s1"),
        project_id: ProjectId::from_canonical(PathBuf::from("/tmp/p")),
        parent_id: None,
        observation: ObservationStatus::Current,
        attention,
        current_action: None,
        wire_title: None,
        model: None,
        usage: None,
        final_assistant_text: None,
        last_user_prompt: None,
        files_touched: vec![],
        recent_actions: vec![],
        created_at: Timestamp::from_epoch_millis(0),
        last_updated: Timestamp::from_epoch_millis(last_updated_ms),
    }
}

fn snap_child(
    id: &'static str,
    parent: Option<&'static str>,
    last_updated_ms: i64,
    attention: AttentionState,
) -> SessionSnapshot {
    SessionSnapshot {
        session_id: SessionId::new(HarnessKind("test"), id),
        parent_id: parent.map(|p| SessionId::new(HarnessKind("test"), p)),
        ..snap(last_updated_ms, attention)
    }
}

/// Every session claimed, as `build_snapshot_core` expects (`naming` must
/// already have claimed each one) — mirrors the identical helper in
/// `json_stream::change_detect`'s tests.
fn naming_for(sessions: &[SessionSnapshot]) -> NamingClaimMap {
    let mut naming = NamingClaimMap::new();
    naming.claim_batch(
        sessions
            .iter()
            .map(|s| LiveSession {
                project_id: s.project_id.clone(),
                session_id: s.session_id.clone(),
                created_at: s.created_at,
            })
            .collect(),
    );
    naming
}

/// The steady-state health fixture these projection tests don't care about.
fn healthy() -> HealthSnapshot {
    HealthSnapshot {
        opencode_state: OpencodeState::SseLive,
        claude_state: ClaudeState::Listening,
        omp_state: OmpState::Listening,
        frame_age: Some(Duration::from_secs(3)),
        claude_envelope_age: None,
    }
}

// --- T19 (`overview.md` R3.4): the `W` arm defers age-demotion to an
// adapter-asserted current liveness. `AttentionState::running_at` builds
// exactly that basis — an open turn on an *untimed* lease (a trusted
// transport), which is what OpenCode admits with (`admit_route` passes
// `None` for its persistent SSE stream).

/// T19 acceptance 2, at the classifier: a turn whose liveness is still
/// asserted is not age-demoted, and nothing about its snapshot is rewritten —
/// no freshness refresh, no `attention` change, no publication.
#[test]
fn running_with_current_liveness_is_not_age_demoted() {
    let s = snap(
        0,
        AttentionState::running_at(Timestamp::from_epoch_millis(0)),
    );
    // 20 minutes of silence against a 15-minute window.
    let now = Timestamp::from_epoch_millis(20 * 60_000);
    let out = reclassify(vec![s.clone()], now, Window::Minutes(15));
    assert_eq!(
        out[0], s,
        "an open turn with current liveness must be returned untouched"
    );
}

/// T19 acceptance 2 and 3, on both surfaces. The TUI model's rendered set and
/// the `--json` projection are both built from the one shared classifier
/// (`json_stream::comparable::build_snapshot_core` runs `reclassify` once), so
/// the exemption and the ordinary demotion must each show up in both — and the
/// surviving turn's recorded activity time stays the source time it arrived
/// with, never refreshed to make it survive.
#[test]
fn open_turn_survives_the_window_while_a_quiet_session_still_demotes_on_both_projections() {
    let now = Timestamp::from_epoch_millis(20 * 60_000);
    let open = snap(
        0,
        AttentionState::running_at(Timestamp::from_epoch_millis(0)),
    );
    let quiet = SessionSnapshot {
        session_id: SessionId::new(HarnessKind("test"), "quiet"),
        attention: AttentionState::needs_you_at(NeedsKind::Nudge, Timestamp::from_epoch_millis(0)),
        ..snap(
            0,
            AttentionState::running_at(Timestamp::from_epoch_millis(0)),
        )
    };
    let sessions = vec![open, quiet];
    let naming = naming_for(&sessions);
    let core = build_snapshot_core(
        sessions,
        &naming,
        Window::Minutes(15),
        &healthy(),
        now,
        "0.1.0-test",
    );

    let inventory = |native_id: &str| {
        core.inventory
            .sessions
            .iter()
            .find(|entry| entry.id == format!("test:{native_id}"))
            .unwrap_or_else(|| panic!("no inventory record for {native_id}"))
    };

    // `--json` projection.
    let open_json = inventory("s1");
    assert_eq!(open_json.classification.state, SessionState::Running);
    assert!(
        open_json.classification.visible,
        "an open turn with current liveness stays visible past `W`"
    );
    assert_eq!(
        open_json.last_activity_at,
        Timestamp::from_epoch_millis(0),
        "and its activity time is still the source's, not a refreshed one"
    );
    let quiet_json = inventory("quiet");
    assert_eq!(quiet_json.classification.state, SessionState::Idle);
    assert!(
        !quiet_json.classification.visible,
        "a session without current liveness is still demoted past `W`"
    );

    // The TUI model's rendered set (`mosaic::view::build_projects`, the same
    // pass the TUI draws its tiles from).
    let tiled: Vec<&str> = core
        .layout
        .projects
        .iter()
        .flat_map(|project| project.sessions.iter())
        .map(|session| session.id.as_str())
        .collect();
    assert!(
        tiled.contains(&"test:s1"),
        "the open turn keeps a tiled row: {tiled:?}"
    );
    assert!(
        !tiled.contains(&"test:quiet"),
        "the demoted session has no tiled row: {tiled:?}"
    );

    // Counts agree with the two classifications, each under its own
    // population (never asserting the two populations are equal).
    assert_eq!(core.inventory.counts.running, 1);
    assert_eq!(core.inventory.counts.idle, 1);
    assert_eq!(core.layout.counts.running, 1);
    assert_eq!(core.layout.counts.idle, 1);
}

#[test]
fn a_stale_parent_with_a_fresh_child_stays_active() {
    // Real case: opencode never bumps a parent's own `updated` when a
    // subagent under it works — parent sits 88 minutes stale, child
    // updated 3 minutes ago. The parent must not be marked Idle.
    let now = Timestamp::from_epoch_millis(90 * 60_000);
    let parent = snap_child(
        "parent",
        None,
        2 * 60_000, // 88 minutes ago
        AttentionState::running_at(Timestamp::from_epoch_millis(0)),
    );
    let child = snap_child(
        "child",
        Some("parent"),
        87 * 60_000, // 3 minutes ago
        AttentionState::running_at(Timestamp::from_epoch_millis(87 * 60_000)),
    );
    let out = reclassify(vec![parent, child], now, Window::Minutes(15));
    let parent_out = out
        .iter()
        .find(|s| s.session_id.native_id == "parent")
        .unwrap();
    assert!(
        matches!(parent_out.attention, AttentionState::Running { .. }),
        "parent must stay active because its child is inside the window"
    );
    // The parent's own last_updated is untouched — still honest.
    assert_eq!(
        parent_out.last_updated,
        Timestamp::from_epoch_millis(2 * 60_000)
    );
}

#[test]
fn a_parent_with_only_stale_children_still_goes_idle() {
    // The child is Running, but stale (outside the window) — R6 keys on a
    // child's own *displayed* attention, which the window pass demotes this
    // child to Idle before R6 ever looks at it. A subagent whose own last
    // update is this old (e.g. one that crashed without a matching `Stop`)
    // must not keep promoting its parent forever.
    let now = Timestamp::from_epoch_millis(90 * 60_000);
    // T19 (R3.4): `W` no longer age-demotes a turn whose adapter still asserts
    // current liveness, so "an old session goes Idle" is stated over an
    // attention `W` still demotes — a completed turn awaiting attention.
    let parent = snap_child(
        "parent",
        None,
        2 * 60_000, // 88 minutes ago
        AttentionState::needs_you_at(NeedsKind::Nudge, Timestamp::from_epoch_millis(0)),
    );
    let child = snap_child(
        "child",
        Some("parent"),
        2 * 60_000, // also 88 minutes ago — no fresh child to rescue it
        AttentionState::needs_you_at(NeedsKind::Nudge, Timestamp::from_epoch_millis(0)),
    );
    let out = reclassify(vec![parent, child], now, Window::Minutes(15));
    let parent_out = out
        .iter()
        .find(|s| s.session_id.native_id == "parent")
        .unwrap();
    assert!(matches!(parent_out.attention, AttentionState::Idle { .. }));
}

#[test]
fn a_childs_own_classification_ignores_its_parents_freshness() {
    // A child with no children of its own gets no effective-timestamp
    // widening from this mechanism — only immediate children rescue a
    // parent, never the reverse (R10: no nesting beyond one level).
    let now = Timestamp::from_epoch_millis(90 * 60_000);
    // T19 (R3.4): see `a_parent_with_only_stale_children_still_goes_idle` —
    // the demoted side of this pair must be an attention `W` still demotes.
    let parent = snap_child(
        "parent",
        None,
        87 * 60_000, // fresh: 3 minutes ago
        AttentionState::needs_you_at(NeedsKind::Nudge, Timestamp::from_epoch_millis(87 * 60_000)),
    );
    let child = snap_child(
        "child",
        Some("parent"),
        2 * 60_000, // stale: 88 minutes ago
        AttentionState::needs_you_at(NeedsKind::Nudge, Timestamp::from_epoch_millis(0)),
    );
    let out = reclassify(vec![parent, child], now, Window::Minutes(15));
    let child_out = out
        .iter()
        .find(|s| s.session_id.native_id == "child")
        .unwrap();
    assert!(matches!(child_out.attention, AttentionState::Idle { .. }));
}

#[test]
fn session_older_than_window_becomes_idle() {
    let now = Timestamp::from_epoch_millis(20 * 60_000); // 20m mark
    let s = snap(
        0, // last updated at t=0, i.e. 20 minutes ago
        AttentionState::needs_you_at(NeedsKind::Nudge, Timestamp::from_epoch_millis(0)),
    );
    let out = reclassify(vec![s], now, Window::Minutes(10));
    assert!(matches!(out[0].attention, AttentionState::Idle { .. }));
}

#[test]
fn session_inside_window_is_left_alone() {
    let now = Timestamp::from_epoch_millis(5 * 60_000);
    let s = snap(
        0,
        AttentionState::running_at(Timestamp::from_epoch_millis(0)),
    );
    let out = reclassify(vec![s], now, Window::Minutes(10));
    assert!(matches!(out[0].attention, AttentionState::Running { .. }));
}

#[test]
fn exactly_at_the_boundary_is_still_active_not_idle() {
    // now - last_updated == window exactly: the contract's cutoff is
    // "more than W minutes old", not "at least W minutes old".
    let now = Timestamp::from_epoch_millis(10 * 60_000);
    let s = snap(
        0,
        AttentionState::running_at(Timestamp::from_epoch_millis(0)),
    );
    let out = reclassify(vec![s], now, Window::Minutes(10));
    assert!(matches!(out[0].attention, AttentionState::Running { .. }));
}

#[test]
fn show_all_never_reclassifies_anything_regardless_of_age() {
    let now = Timestamp::from_epoch_millis(10_000 * 60_000);
    let s = snap(
        0,
        AttentionState::needs_you_at(NeedsKind::Nudge, Timestamp::from_epoch_millis(0)),
    );
    let out = reclassify(vec![s], now, Window::All);
    assert!(matches!(out[0].attention, AttentionState::NeedsYou { .. }));
}

#[test]
fn r6_needs_you_parent_with_a_running_child_is_displayed_running() {
    // R6: a running subagent forces the parent's own badge to Running, even
    // though the parent's own last event was an ordinary NeedsYou.
    let now = Timestamp::from_epoch_millis(0);
    let parent = snap_child(
        "parent",
        None,
        0,
        AttentionState::needs_you_at(NeedsKind::Nudge, Timestamp::from_epoch_millis(0)),
    );
    let child = snap_child(
        "child",
        Some("parent"),
        0,
        AttentionState::running_at(Timestamp::from_epoch_millis(5)),
    );
    let out = reclassify(vec![parent, child], now, Window::All);
    let parent_out = out
        .iter()
        .find(|s| s.session_id.native_id == "parent")
        .unwrap();
    assert!(matches!(
        parent_out.attention,
        AttentionState::Running { .. }
    ));
}

#[test]
fn r6_parent_with_no_running_children_is_unchanged() {
    let now = Timestamp::from_epoch_millis(0);
    let parent = snap_child(
        "parent",
        None,
        0,
        AttentionState::needs_you_at(NeedsKind::Nudge, Timestamp::from_epoch_millis(0)),
    );
    let child_needs_you = snap_child(
        "child1",
        Some("parent"),
        0,
        AttentionState::needs_you_at(NeedsKind::Nudge, Timestamp::from_epoch_millis(0)),
    );
    let child_idle = snap_child(
        "child2",
        Some("parent"),
        0,
        AttentionState::Idle {
            last_update: Timestamp::from_epoch_millis(0),
        },
    );
    let out = reclassify(vec![parent, child_needs_you, child_idle], now, Window::All);
    let parent_out = out
        .iter()
        .find(|s| s.session_id.native_id == "parent")
        .unwrap();
    assert!(matches!(
        parent_out.attention,
        AttentionState::NeedsYou { .. }
    ));
}

#[test]
fn r6_overrides_window_demotion_to_idle() {
    // The parent's own last_updated is stale enough to be demoted to Idle
    // by the window rule on its own — but the child is fresh (inside the
    // window) and still Running by the time R6 looks at it, so R6 must
    // override the demotion instead of leaving the parent Idle. (Note:
    // R3.3's freshest-child widening, tested separately above, already
    // keeps a parent's *own prior* attention from being demoted whenever
    // any child is fresh, regardless of the child's attention type. This
    // test's parent starts as NeedsYou specifically to isolate R6's own
    // effect — turning that surviving NeedsYou into Running — from R3.3's.)
    let now = Timestamp::from_epoch_millis(90 * 60_000);
    let parent = snap_child(
        "parent",
        None,
        2 * 60_000, // 88 minutes ago
        AttentionState::needs_you_at(NeedsKind::Nudge, Timestamp::from_epoch_millis(2 * 60_000)),
    );
    let child = snap_child(
        "child",
        Some("parent"),
        87 * 60_000, // 3 minutes ago — inside the window
        AttentionState::running_at(Timestamp::from_epoch_millis(87 * 60_000)),
    );
    let out = reclassify(vec![parent, child], now, Window::Minutes(15));
    let parent_out = out
        .iter()
        .find(|s| s.session_id.native_id == "parent")
        .unwrap();
    assert!(matches!(
        parent_out.attention,
        AttentionState::Running { .. }
    ));
}

#[test]
fn r6_promoted_parent_carries_the_earliest_running_childs_turn_started() {
    let now = Timestamp::from_epoch_millis(0);
    let parent = snap_child(
        "parent",
        None,
        0,
        AttentionState::Idle {
            last_update: Timestamp::from_epoch_millis(0),
        },
    );
    let child_a = snap_child(
        "child_a",
        Some("parent"),
        0,
        AttentionState::running_at(Timestamp::from_epoch_millis(50)),
    );
    let child_b = snap_child(
        "child_b",
        Some("parent"),
        0,
        AttentionState::running_at(Timestamp::from_epoch_millis(10)),
    );
    let out = reclassify(vec![parent, child_a, child_b], now, Window::All);
    let parent_out = out
        .iter()
        .find(|s| s.session_id.native_id == "parent")
        .unwrap();
    assert_eq!(
        parent_out.attention,
        AttentionState::running_at(Timestamp::from_epoch_millis(10))
    );
}

/// T21, at the classifier and on both projections: an unattested observation
/// is the visible `Unknown` state strictly inside `W`, and `Idle` — hidden,
/// counted idle — at and outside it.
///
/// The bound is decided once, in the shared pass: the `--json` inventory
/// classification and the TUI model's tiled set are both built from it
/// (`build_snapshot_core` runs `reclassify` exactly once), so the state,
/// visibility and counts they report cannot disagree.
#[test]
fn unavailable_observation_is_unknown_just_inside_w_and_idle_at_and_outside_it() {
    let within = Window::Minutes(15);
    let cutoff = 15 * 60_000;
    let frame_ms = 60 * 60_000;
    let frame = Timestamp::from_epoch_millis(frame_ms);

    // One session's own activity, placed at each of the three boundary
    // points relative to this frame, always an unavailable current-turn
    // observation.
    let unobserved = |id: &'static str, age_ms: i64| {
        let mut s = snap_child(
            id,
            None,
            frame_ms - age_ms,
            AttentionState::Idle {
                last_update: Timestamp::from_epoch_millis(0),
            },
        );
        s.observation = ObservationStatus::Unavailable;
        s
    };

    let inside = reclassify(vec![unobserved("s1", cutoff - 1)], frame, within);
    assert_eq!(
        inside[0].observation,
        ObservationStatus::Unavailable,
        "one millisecond inside `W` the reading is still the visible unknown state"
    );
    let (inventory, tiled) = projected(vec![inside[0].clone()], frame);
    assert_eq!(
        classification_of(&inventory, "s1").state,
        SessionState::Unknown
    );
    assert!(classification_of(&inventory, "s1").visible);
    assert!(tiled.contains(&"test:s1".to_string()));

    // At `W` and past it the reading has outlived its evidence (T21's bound is
    // strict: at `W` is already outside).
    for (label, age_ms) in [("at `W`", cutoff), ("past `W`", cutoff + 1)] {
        let (inventory, tiled) = projected(vec![unobserved("s1", age_ms)], frame);
        let classification = classification_of(&inventory, "s1");
        assert_eq!(
            classification.state,
            SessionState::Idle,
            "an unattested observation at or outside `W` is idle ({label})"
        );
        assert!(!classification.visible, "and hidden ({label})");
        assert!(
            !tiled.contains(&"test:s1".to_string()),
            "and has no tile ({label})"
        );
    }

    // Counts agree with the states, under one population for both projections.
    let mixed = vec![
        unobserved("fresh", cutoff - 1),
        unobserved("stale", cutoff + 1),
    ];
    let naming = naming_for(&mixed);
    let core = build_snapshot_core(mixed, &naming, within, &healthy(), frame, "0.1.0-test");
    assert_eq!(core.inventory.counts.unknown, 1, "only the in-`W` record");
    assert_eq!(
        core.layout.counts.unknown, core.inventory.counts.unknown,
        "both projections count the same unknown population here"
    );
    assert_eq!(
        core.inventory.counts.idle, 1,
        "the stale record is counted idle"
    );
    assert_eq!(core.layout.counts.idle, core.inventory.counts.idle);
}

/// T21 acceptance 1: one shared classifier, two projections that cannot
/// disagree.
///
/// The same input — one session for each class the bound touches — is read
/// back from all three consumer-facing surfaces the one pass produces: the
/// `--json` inventory classification, the `--json` layout entry, and the TUI
/// model's tiled set. State, visibility and counts must match everywhere,
/// which is only possible because `build_snapshot_core` runs `reclassify`
/// exactly once and neither projection classifies anything itself.
#[test]
fn both_projections_agree_on_the_bounded_unknown_state() {
    let within = Window::Minutes(15);
    let frame_ms = 60 * 60_000;
    let frame = Timestamp::from_epoch_millis(frame_ms);
    let age = |age_ms: i64| frame_ms - age_ms;

    let unobserved = |id: &'static str, age_ms: i64| {
        let mut s = snap_child(
            id,
            None,
            age(age_ms),
            AttentionState::Idle {
                last_update: Timestamp::from_epoch_millis(0),
            },
        );
        s.observation = ObservationStatus::Unavailable;
        s
    };
    let sessions = vec![
        // Inside `W`: the visible unknown state.
        unobserved("fresh_unknown", 60_000),
        // Outside `W`: the same marker, aged out to idle.
        unobserved("stale_unknown", 20 * 60_000),
        // Event-attested liveness, untouched by `W` (T19 acceptance 2).
        snap_child(
            "attested_running",
            None,
            age(20 * 60_000),
            AttentionState::running_at(Timestamp::from_epoch_millis(age(20 * 60_000))),
        ),
        // An ordinary quiet session, still demoted by age as always.
        snap_child(
            "quiet",
            None,
            age(20 * 60_000),
            AttentionState::needs_you_at(NeedsKind::Nudge, Timestamp::from_epoch_millis(0)),
        ),
    ];
    let naming = naming_for(&sessions);
    let core = build_snapshot_core(sessions, &naming, within, &healthy(), frame, "0.1.0-test");

    let inventory: Vec<(String, crate::json_stream::dto::ClassificationDto)> = core
        .inventory
        .sessions
        .iter()
        .map(|s| (s.id.clone(), s.classification))
        .collect();
    let tiled: Vec<String> = core
        .layout
        .projects
        .iter()
        .flat_map(|project| project.sessions.iter())
        .map(|session| session.id.clone())
        .collect();
    let layout: Vec<(String, SessionState)> = core
        .layout
        .projects
        .iter()
        .flat_map(|project| project.sessions.iter())
        .map(|session| (session.id.clone(), session.state))
        .collect();

    for (expected_id, expected_state, expected_visible) in [
        ("test:fresh_unknown", SessionState::Unknown, true),
        ("test:stale_unknown", SessionState::Idle, false),
        ("test:attested_running", SessionState::Running, true),
        ("test:quiet", SessionState::Idle, false),
    ] {
        let classification = classification_of(&inventory, &expected_id["test:".len()..]);
        assert_eq!(classification.state, expected_state, "{expected_id}: state");
        assert_eq!(
            classification.visible, expected_visible,
            "{expected_id}: visibility"
        );
        let layout_state = layout
            .iter()
            .find(|(id, _)| id == expected_id)
            .map(|(_, state)| *state);
        assert_eq!(
            layout_state,
            expected_visible.then_some(expected_state),
            "{expected_id}: the layout projection carries exactly the tiled states"
        );
        assert_eq!(
            tiled.contains(&expected_id.to_string()),
            expected_visible,
            "{expected_id}: and the TUI model agrees on visibility"
        );
    }

    // Counts are equal under one population (no subagents in this fixture) and
    // agree with the per-session states above.
    assert_eq!(core.inventory.counts, core.layout.counts);
    assert_eq!(core.inventory.counts.projects, 1);
    assert_eq!(core.inventory.counts.sessions, 4);
    assert_eq!(core.inventory.counts.running, 1);
    assert_eq!(core.inventory.counts.needs_you, 0);
    assert_eq!(core.inventory.counts.idle, 2);
    assert_eq!(core.inventory.counts.unknown, 1);
}

/// T21: outside `W` an uncertainty inherited from a child is `Idle` too, and
/// an uncertain child that is itself stale contributes nothing at all.
#[test]
fn unavailable_observation_outside_the_window_is_idle_and_promotes_nobody() {
    let now = Timestamp::from_epoch_millis(90 * 60_000);
    let mut parent = snap_child(
        "parent",
        None,
        0,
        AttentionState::Idle {
            last_update: Timestamp::from_epoch_millis(0),
        },
    );
    let mut child = snap_child(
        "child",
        Some("parent"),
        0,
        AttentionState::running_at(Timestamp::from_epoch_millis(0)),
    );
    parent.observation = ObservationStatus::Unavailable;
    child.observation = ObservationStatus::Unavailable;
    let (inventory, tiled) = projected(vec![parent, child], now);

    assert_eq!(
        classification_of(&inventory, "parent").state,
        SessionState::Idle,
        "a stale unattested observation is idle outside `W`"
    );
    assert!(!classification_of(&inventory, "parent").visible);
    assert!(
        !tiled.contains(&"test:parent".to_string()),
        "and it is never rendered as `Unknown` past `W`: {tiled:?}"
    );
    assert_eq!(
        classification_of(&inventory, "child").state,
        SessionState::Idle,
        "and the child that carried the observation ages out with it"
    );
}

// --- T19 v4 Rule 3 (`T19-opencode-heartbeat-removal.md`), the rollup stage.
// Aggregation consumes each child's *post-attestation* effective
// classification: it may preserve or weaken a child's certainty, never
// strengthen `Unknown` into `Running`. Every direction is asserted on both
// projections, because the rollup feeds the one classifier they share.

/// The `--json` classification of every inventory record plus the TUI model's
/// tiled set, both from the one shared pass (same helper shape as
/// `reclassify_lease_tests`).
fn projected(
    sessions: Vec<SessionSnapshot>,
    now: Timestamp,
) -> (
    Vec<(String, crate::json_stream::dto::ClassificationDto)>,
    Vec<String>,
) {
    let naming = naming_for(&sessions);
    let core = build_snapshot_core(
        sessions,
        &naming,
        Window::Minutes(15),
        &healthy(),
        now,
        "0.1.0-test",
    );
    let inventory = core
        .inventory
        .sessions
        .iter()
        .map(|s| (s.id.clone(), s.classification))
        .collect();
    let tiled = core
        .layout
        .projects
        .iter()
        .flat_map(|project| project.sessions.iter())
        .map(|session| session.id.clone())
        .collect();
    (inventory, tiled)
}

fn classification_of(
    inventory: &[(String, crate::json_stream::dto::ClassificationDto)],
    id: &str,
) -> crate::json_stream::dto::ClassificationDto {
    inventory
        .iter()
        .find(|(record, _)| record == &format!("test:{id}"))
        .unwrap_or_else(|| panic!("no inventory record for {id}"))
        .1
}

/// Rule 3(a): a child that is *currently* `Running` promotes its parent to
/// `Running` — both when that child is event-attested and when its open
/// assertion is a fresh observation still inside `W`. The parent's own turn
/// closed long ago, so the promotion is what keeps its work visible.
#[test]
fn rollup_promotes_running_from_a_currently_running_child() {
    let now = Timestamp::from_epoch_millis(20 * 60_000);
    for (label, child) in [
        (
            "event-attested",
            snap_child(
                "child",
                Some("parent"),
                19 * 60_000,
                AttentionState::running_at(Timestamp::from_epoch_millis(19 * 60_000)),
            ),
        ),
        (
            "freshly observed",
            snap_child(
                "child",
                Some("parent"),
                19 * 60_000,
                AttentionState::running_first_observed_at(Timestamp::from_epoch_millis(
                    19 * 60_000,
                )),
            ),
        ),
    ] {
        let parent = snap_child(
            "parent",
            None,
            0,
            AttentionState::needs_you_at(NeedsKind::Nudge, Timestamp::from_epoch_millis(0)),
        );
        let (inventory, tiled) = projected(vec![parent, child], now);
        let parent = classification_of(&inventory, "parent");
        assert_eq!(
            parent.state,
            SessionState::Running,
            "a currently running child must promote its parent ({label})"
        );
        assert!(parent.visible);
        assert!(
            tiled.contains(&"test:parent".to_string()),
            "and the parent is tiled ({label}): {tiled:?}"
        );
    }
}

/// Rule 3(b): a child whose current turn cannot be established rolls up **at
/// most `Unknown`** — it may never be upgraded back to `Running` at the
/// parent. The child must be inside `W` for that to reach the parent at all
/// (T21): a child that is itself stale outside `W` is `Idle` and contributes
/// nothing, which is the second half of this test.
#[test]
fn rollup_weakens_an_uncertain_child_to_unknown_at_the_parent() {
    let now = Timestamp::from_epoch_millis(20 * 60_000);
    // The parent has nothing current of its own (an ordinary settled `Idle`),
    // so the rollup is what decides what it displays.
    let parent = || {
        snap_child(
            "parent",
            None,
            0,
            AttentionState::Idle {
                last_update: Timestamp::from_epoch_millis(0),
            },
        )
    };
    // A fresh observation that could not establish the turn — inside `W`.
    let uncertain = |last_updated_ms: i64| {
        let mut child = snap_child(
            "child",
            Some("parent"),
            last_updated_ms,
            AttentionState::Idle {
                last_update: Timestamp::from_epoch_millis(last_updated_ms),
            },
        );
        child.observation = ObservationStatus::Unavailable;
        child
    };

    let (inventory, tiled) = projected(vec![parent(), uncertain(20 * 60_000)], now);
    let parent_classification = classification_of(&inventory, "parent");
    assert_ne!(
        parent_classification.state,
        SessionState::Running,
        "an uncertain child may not hand its parent `Running`"
    );
    assert_eq!(
        parent_classification.state,
        SessionState::Unknown,
        "it rolls up as uncertainty at most"
    );
    assert!(
        parent_classification.visible,
        "and the parent stays visible inside `W`"
    );
    assert!(tiled.contains(&"test:parent".to_string()), "{tiled:?}");
    // The uncertain child itself is the visible unknown state too.
    let child = classification_of(&inventory, "child");
    assert_eq!(child.state, SessionState::Unknown);
    assert!(child.visible);

    // The same shape a window later: the child's evidence has aged out, so it
    // is `Idle` — out of the rollup entirely — and never `Unknown` at the
    // parent either.
    let later = Timestamp::from_epoch_millis(20 * 60_000 + 16 * 60_000);
    let (inventory, tiled) = projected(vec![parent(), uncertain(20 * 60_000)], later);
    assert_eq!(
        classification_of(&inventory, "parent").state,
        SessionState::Idle,
        "a stale uncertain child contributes nothing"
    );
    assert!(!classification_of(&inventory, "parent").visible);
    assert!(!tiled.contains(&"test:parent".to_string()), "{tiled:?}");
    assert_eq!(
        classification_of(&inventory, "child").state,
        SessionState::Idle,
        "and the child itself is idle, not unknown"
    );
}

/// Rule 3(c): with mixed children a truthfully `Running` child always wins
/// `Running`; with no such child but at least one uncertain one, the parent
/// inherits `Unknown`. Both children are inside `W` — outside it the uncertain
/// one is simply `Idle` and drops out of the rollup (T21).
#[test]
fn rollup_prefers_a_truthful_running_child_over_an_uncertain_one() {
    let now = Timestamp::from_epoch_millis(20 * 60_000);
    let parent = || {
        snap_child(
            "parent",
            None,
            0,
            AttentionState::Idle {
                last_update: Timestamp::from_epoch_millis(0),
            },
        )
    };
    let uncertain = || {
        let mut child = snap_child(
            "child_a",
            Some("parent"),
            20 * 60_000,
            AttentionState::Idle {
                last_update: Timestamp::from_epoch_millis(20 * 60_000),
            },
        );
        child.observation = ObservationStatus::Unavailable;
        child
    };
    let running = snap_child(
        "child_b",
        Some("parent"),
        19 * 60_000,
        AttentionState::running_at(Timestamp::from_epoch_millis(19 * 60_000)),
    );
    let (inventory, tiled) = projected(vec![parent(), uncertain(), running], now);
    assert_eq!(
        classification_of(&inventory, "parent").state,
        SessionState::Running,
        "one truthfully running child is enough"
    );
    assert!(tiled.contains(&"test:parent".to_string()));

    // Drop the running child: uncertainty is the most that may roll up.
    let (inventory, _) = projected(vec![parent(), uncertain()], now);
    assert_eq!(
        classification_of(&inventory, "parent").state,
        SessionState::Unknown
    );
}

/// Rule 3(d): a child's uncertainty never overwrites the parent's own current,
/// directly-evidenced attention. The parent here is inside `W` with its own
/// live `NeedsYou` verdict while a child is uncertain.
#[test]
fn rollup_does_not_overwrite_a_parents_own_current_attention() {
    let now = Timestamp::from_epoch_millis(20 * 60_000);
    let parent = snap_child(
        "parent",
        None,
        19 * 60_000,
        AttentionState::needs_you_at(NeedsKind::Nudge, Timestamp::from_epoch_millis(19 * 60_000)),
    );
    let child = snap_child(
        "child",
        Some("parent"),
        0,
        AttentionState::running_first_observed_at(Timestamp::from_epoch_millis(0)),
    );
    let (inventory, tiled) = projected(vec![parent, child], now);
    let parent = classification_of(&inventory, "parent");
    assert_eq!(
        parent.state,
        SessionState::NeedsYou,
        "the parent's own current verdict outranks a child's uncertainty"
    );
    assert!(parent.visible);
    assert!(tiled.contains(&"test:parent".to_string()));
}

/// Rule 3(e): closed and `Idle` children promote nothing — a parent whose only
/// children are finished stays exactly as `W` left it.
#[test]
fn rollup_promotes_nothing_from_closed_or_idle_children() {
    let now = Timestamp::from_epoch_millis(20 * 60_000);
    let parent = snap_child(
        "parent",
        None,
        0,
        AttentionState::needs_you_at(NeedsKind::Nudge, Timestamp::from_epoch_millis(0)),
    );
    let closed_child = snap_child(
        "child_a",
        Some("parent"),
        0,
        AttentionState::needs_you_at(NeedsKind::Nudge, Timestamp::from_epoch_millis(0)),
    );
    let idle_child = snap_child(
        "child_b",
        Some("parent"),
        0,
        AttentionState::needs_you_at(NeedsKind::Nudge, Timestamp::from_epoch_millis(0)),
    );
    let (inventory, tiled) = projected(vec![parent, closed_child, idle_child], now);
    let parent = classification_of(&inventory, "parent");
    assert_eq!(
        parent.state,
        SessionState::Idle,
        "no child contributes a promotion here"
    );
    assert!(!parent.visible);
    assert!(!tiled.contains(&"test:parent".to_string()));
}
