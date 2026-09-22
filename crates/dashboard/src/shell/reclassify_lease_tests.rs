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
use std::time::{Duration, Instant};

use super::reclassify;
use crate::health::{ClaudeState, HealthSnapshot, OmpState, OpencodeState};
use crate::json_stream::comparable::build_snapshot_core;
use crate::json_stream::dto::SessionState;
use crate::naming::{LiveSession, NamingClaimMap};
use crate::session_state::events::Descriptor;
use crate::session_state::events::{
    AttentionDetail, CanonicalEvent, CanonicalEventKind, ContentObservation, DescriptorObservation,
    EventCause, ObservedField, ObservedTurn, ToolBehavior, ToolId, ToolOutcome, TurnOutcome,
};
use crate::session_state::machine::{
    Publication, SessionKey, SessionMachine, SessionProjection, MAX_LIFETIME_MILLIS,
};
use crate::shell::window::Window;
use crate::snapshot::{
    AttentionState, Category, HarnessKind, NeedsKind, ObservationStatus, OpenAuthority, ProjectId,
    SessionId, SessionSnapshot, Timestamp,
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

/// T19 required behavior 6: the new `W`-arm exemption is unreachable for a
/// lease-governed (Claude) session, so its demotion is unchanged before T17
/// replaces the lease with the probe lane.
///
/// Two facts make it unreachable, both checked here. (1) The lease pass runs
/// *before* the `W` arm and demotes a `Running` whose basis no longer reads
/// `Running` — so by the time the `W` arm could exempt anything, an expired
/// lease has already produced `Stale`, not `Running`. (2) A lease-governed
/// session that is *still* `Running` is by construction inside the lease
/// (`MAX_LIFETIME_MILLIS`, 10 minutes), which is shorter than the product's
/// default `W` (15 minutes) — the inequality asserted at the end.
#[test]
fn claude_lease_expiry_still_demotes_under_the_new_w_arm_rule() {
    let now = Instant::now();
    let mut machine = fresh_machine();
    let opened = expect_snapshot(
        machine
            .apply(ev(CanonicalEventKind::TurnStarted, 0), now)
            .publication,
    );

    // Twenty minutes of silence against a 15-minute window: past `W`, and well
    // past the lease. Had the lease pass left it `Running`, the new `W`-arm
    // exemption would have kept it on screen — it must instead be demoted.
    let frame_now = ts(20 * 60_000);
    let snapshot = snapshot_from(opened, ts(0));
    let out = reclassify(vec![snapshot], frame_now, Window::Minutes(15));
    assert!(
        !matches!(out[0].attention, AttentionState::Running { .. }),
        "a lease-expired Claude turn must demote, got {:?}",
        out[0].attention
    );

    // The lease pass's own verdict, read a frame *inside* `W` but past the
    // lease: `Stale` — the same demotion T01c shipped, reached by the lease
    // rather than by `W`, and therefore never exempt.
    let mut machine = fresh_machine();
    let opened = expect_snapshot(
        machine
            .apply(ev(CanonicalEventKind::TurnStarted, 0), now)
            .publication,
    );
    let lease_frame = ts(MAX_LIFETIME_MILLIS + 1);
    let out = reclassify(
        vec![snapshot_from(opened, ts(0))],
        lease_frame,
        Window::Minutes(15),
    );
    assert!(
        matches!(out[0].attention, AttentionState::Stale { .. }),
        "a lease-expired Claude turn inside `W` must read `Stale` as before, got {:?}",
        out[0].attention
    );

    // The inequality the unreachability rests on (default `W` = 15 minutes):
    // a lease-governed session still reading `Running` is by construction
    // younger than `W`. Asserted at compile time so it cannot silently drift.
    const _: () = assert!(MAX_LIFETIME_MILLIS < 15 * 60_000);
}

// --- T19 (`overview.md` R3.4): the amended `W` rule, proven through the real
// machine for the case v1 missed, on the one classifier both projections
// share. Every attention value below is produced by a real `SessionMachine`
// at publish time — never hand-built — because the invariant under test is
// precisely that the producers forward the basis.

/// An OpenCode-shaped machine: admitted with `None`, because its persistent
/// SSE stream is trusted to report every completion
/// (`session_state::registry`'s admission contract) — so an open turn/tool
/// never expires on time alone.
fn opencode_machine() -> SessionMachine {
    SessionMachine::new(key(), Descriptor::default(), ts(0), None)
}

/// The wait v1 lost: an open tool plus the matching
/// `HumanAttentionRequested`, i.e. a genuinely blocked turn whose badge is
/// `NeedsYou` (the wait outranks the turn in `attention()`'s precedence
/// chain). Returns the projection published for the wait.
fn tool_then_permission_wait(machine: &mut SessionMachine, now: Instant) -> SessionProjection {
    machine.apply(ev(ordinary_tool("t1"), 1), now);
    expect_snapshot(
        machine
            .apply(
                ev(
                    CanonicalEventKind::HumanAttentionRequested {
                        kind: NeedsKind::Permission,
                        related_tool: Some(ToolId::new("t1")),
                        text: None,
                        detail: AttentionDetail::Primary,
                    },
                    2,
                ),
                now,
            )
            .publication,
    )
}

/// A closed turn that leaves a terminal verdict behind — the *other*
/// `NeedsYou` producer, whose basis is the same machine basis with nothing
/// open.
fn turn_then_verdict(machine: &mut SessionMachine, now: Instant) -> SessionProjection {
    machine.apply(ev(CanonicalEventKind::TurnStarted, 0), now);
    expect_snapshot(
        machine
            .apply(
                ev(
                    CanonicalEventKind::TurnEnded {
                        outcome: Some(TurnOutcome::Succeeded),
                        attention: Some(NeedsKind::Nudge),
                        text: None,
                    },
                    5,
                ),
                now,
            )
            .publication,
    )
}

/// Every session claimed, as `build_snapshot_core` expects.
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

/// The steady-state health fixture these projection checks don't care about.
fn healthy() -> HealthSnapshot {
    HealthSnapshot {
        opencode_state: OpencodeState::SseLive,
        claude_state: ClaudeState::Listening,
        omp_state: OmpState::Listening,
        frame_age: Some(Duration::from_secs(3)),
        claude_envelope_age: None,
    }
}

/// The `--json` classification and the TUI model's tiled set for one
/// snapshot, both built from the single shared pass.
fn projections(
    snapshot: SessionSnapshot,
    now: Timestamp,
) -> (crate::json_stream::dto::ClassificationDto, Vec<String>) {
    let sessions = vec![snapshot];
    let naming = naming_for(&sessions);
    let core = build_snapshot_core(
        sessions,
        &naming,
        Window::Minutes(15),
        &healthy(),
        now,
        "0.1.0-test",
    );
    let classification = core
        .inventory
        .sessions
        .iter()
        .find(|entry| entry.id == "test:s1")
        .expect("inventory record for the fixture session")
        .classification;
    let tiled = core
        .layout
        .projects
        .iter()
        .flat_map(|project| project.sessions.iter())
        .map(|session| session.id.clone())
        .collect();
    (classification, tiled)
}

/// T19 acceptance 2 — the v1 falsifier, now the primary positive control.
///
/// An untimed (trusted-transport) session with an open tool and the matching
/// permission wait is, after twenty minutes of silence, still `NeedsYou` and
/// still visible in the TUI model's rendered set and in the `--json`
/// projection, with its recorded activity time still the wait's own. The
/// `heartbeat_eligible` precondition records that the deleted lane would
/// have republished this session every 30 seconds — so the visibility it
/// preserved is exactly the visibility the amended rule must reproduce.
#[test]
fn untimed_active_wait_stays_needs_you_past_the_window_on_both_projections() {
    let now = Instant::now();
    let mut machine = opencode_machine();
    let projection = tool_then_permission_wait(&mut machine, now);

    let AttentionState::NeedsYou { liveness, .. } = projection.attention else {
        panic!(
            "expected the wait to win the badge, got {:?}",
            projection.attention
        );
    };
    assert_eq!(
        liveness.category(ts(20 * 60_000)),
        Category::Running,
        "a wait masking an open turn carries a basis that is still live"
    );
    assert!(
        machine.heartbeat_eligible_now(ts(20 * 60_000)),
        "precondition: the deleted 30-second lane would have republished this session"
    );

    let snapshot = snapshot_from(projection, ts(2));
    let frame = ts(20 * 60_000);
    let out = reclassify(vec![snapshot.clone()], frame, Window::Minutes(15));
    assert_eq!(
        out[0], snapshot,
        "a live wait must survive `W` completely untouched"
    );

    let (classification, tiled) = projections(snapshot, frame);
    assert_eq!(classification.state, SessionState::NeedsYou);
    assert!(
        classification.visible,
        "and it must stay visible in the `--json` projection"
    );
    assert!(
        tiled.contains(&"test:s1".to_string()),
        "and keep its tile in the TUI model: {tiled:?}"
    );
}

/// T19 acceptance 3 — the no-false-positive direction. A `NeedsYou` that is
/// only a closed turn's terminal verdict carries the same machine basis,
/// which reports nothing open, so `W` demotes it exactly as before: a
/// historical badge may not be kept current on either projection.
#[test]
fn closed_verdict_needs_you_demotes_past_the_window_on_both_projections() {
    let now = Instant::now();
    let mut machine = opencode_machine();
    let projection = turn_then_verdict(&mut machine, now);

    let AttentionState::NeedsYou { liveness, .. } = projection.attention else {
        panic!(
            "expected the verdict to win the badge, got {:?}",
            projection.attention
        );
    };
    assert_ne!(
        liveness.category(ts(20 * 60_000)),
        Category::Running,
        "a closed verdict carries a basis with nothing open"
    );

    let snapshot = snapshot_from(projection, ts(5));
    let frame = ts(20 * 60_000);
    let out = reclassify(vec![snapshot.clone()], frame, Window::Minutes(15));
    assert!(
        matches!(out[0].attention, AttentionState::Idle { .. }),
        "a closed verdict must still be demoted by `W`, got {:?}",
        out[0].attention
    );

    let (classification, tiled) = projections(snapshot, frame);
    assert_eq!(classification.state, SessionState::Idle);
    assert!(
        !classification.visible,
        "and it must not stay visible in the `--json` projection"
    );
    assert!(
        !tiled.contains(&"test:s1".to_string()),
        "nor keep a tile in the TUI model: {tiled:?}"
    );
}

/// T19 acceptance 4 — the timed direction, on both sides of the lease.
///
/// A lease-bound active wait (a Claude-shaped admission) is exempt while its
/// basis still categorizes it live — proven against a deliberately narrow
/// 5-minute window so the exemption, not the window, is what keeps it on
/// screen — and demotes again the moment the lease stops vouching for it.
/// The lease keeps its authority over what it governs; the rule only stops
/// the window from erasing a live assertion.
#[test]
fn lease_bound_active_wait_stays_visible_inside_its_lease_and_demotes_after_expiry() {
    let now = Instant::now();
    let mut machine = fresh_machine();
    let projection = tool_then_permission_wait(&mut machine, now);
    let snapshot = snapshot_from(projection, ts(2));

    // Six minutes of silence: past a five-minute window, still inside the
    // ten-minute lease.
    let inside_lease = reclassify(vec![snapshot.clone()], ts(6 * 60_000), Window::Minutes(5));
    assert!(
        matches!(inside_lease[0].attention, AttentionState::NeedsYou { .. }),
        "inside its lease the adapter still vouches for the wait, got {:?}",
        inside_lease[0].attention
    );

    // Past the lease: the basis stops reading `Running`, so the ordinary
    // window demotion applies again.
    let past_lease = reclassify(
        vec![snapshot],
        ts(MAX_LIFETIME_MILLIS + 60_000),
        Window::Minutes(5),
    );
    assert!(
        matches!(past_lease[0].attention, AttentionState::Idle { .. }),
        "once the lease stops vouching, `W` demotes again, got {:?}",
        past_lease[0].attention
    );
}

/// T19 v3 acceptance 13 direction one as amended by T21: an **observation-only**
/// open.
///
/// A source reading (`SessionObserved`/`OpenNow`, the shape the OpenCode REST
/// paths emit) opens a `FirstObservedOpen` turn with no event attesting the
/// work, so its authority is `Observed`. Inside `W` it is a current claim and
/// shows as `Running`; at and past `W` the reading has outlived its own
/// evidence, and since nothing attests the turn the session is **`Idle`** —
/// hidden and counted idle on both projections, never `Unknown` and never
/// still asserted as current (`T21-stale-unknown-becomes-idle.md`).
#[test]
fn observation_only_open_expires_into_idle_past_the_window_on_both_projections() {
    let now = Instant::now();
    let mut machine = opencode_machine();
    let projection = expect_snapshot(
        machine
            .apply(
                no_op_observation(
                    2,
                    ObservedTurn::OpenNow {
                        observed_open_at: ts(2),
                    },
                ),
                now,
            )
            .publication,
    );
    let AttentionState::Running { liveness, .. } = projection.attention else {
        panic!(
            "expected an observed-open turn, got {:?}",
            projection.attention
        );
    };
    assert_eq!(liveness.open_authority(), Some(OpenAuthority::Observed));

    let snapshot = snapshot_from(projection, ts(2));
    let cutoff_ms = 15 * 60_000;

    // Inside `W` — down to the last millisecond before the boundary — the
    // reading is still current and `W` leaves the snapshot completely alone.
    let inside_frame = ts(2 + cutoff_ms - 1);
    let inside = reclassify(vec![snapshot.clone()], inside_frame, Window::Minutes(15));
    assert_eq!(
        inside[0], snapshot,
        "inside `W` the reading is still current"
    );
    let (classification, tiled) = projections(snapshot.clone(), inside_frame);
    assert_eq!(classification.state, SessionState::Running);
    assert!(classification.visible);
    assert!(tiled.contains(&"test:s1".to_string()));

    // At `W` and past it the claim is retired and the session is `Idle`.
    for (label, frame_ms) in [
        ("exactly at `W`", 2 + cutoff_ms),
        ("past `W`", 2 + cutoff_ms + 1),
        ("well past `W`", 2 + 16 * 60_000),
    ] {
        let frame = ts(frame_ms);
        let out = reclassify(vec![snapshot.clone()], frame, Window::Minutes(15));
        assert_eq!(
            out[0].observation,
            ObservationStatus::Current,
            "an expired reading is not the unknown state any more ({label})"
        );
        assert!(
            matches!(out[0].attention, AttentionState::Idle { .. }),
            "the unsupported assertion is retired, and the session is idle ({label}): {:?}",
            out[0].attention
        );
        assert_eq!(
            out[0].last_updated, snapshot.last_updated,
            "nothing refreshed its recorded activity time ({label})"
        );

        let (classification, tiled) = projections(snapshot.clone(), frame);
        assert_eq!(
            classification.state,
            SessionState::Idle,
            "both projections classify it idle ({label})"
        );
        assert!(!classification.visible, "and it is hidden ({label})");
        assert!(
            !tiled.contains(&"test:s1".to_string()),
            "with no tile in the TUI model ({label}): {tiled:?}"
        );
    }
}

/// T19 v3 acceptance 13, direction two: an **event-attested** turn.
///
/// On OpenCode's loss-detecting stream a real event is a standing assertion —
/// the adapter's own liveness judgment bounds it (a trusted transport here),
/// so it stays `Running` past `W` and is not rewritten to `Unknown`; the
/// terminal that closes it hands the session back to `W` like any other quiet
/// one.
#[test]
fn event_attested_turn_stays_running_past_the_window_until_a_terminal_closes_it() {
    let now = Instant::now();
    let mut machine = opencode_machine();
    let opened = expect_snapshot(
        machine
            .apply(ev(CanonicalEventKind::TurnStarted, 0), now)
            .publication,
    );
    let AttentionState::Running { liveness, .. } = opened.attention else {
        panic!("expected a running turn, got {:?}", opened.attention);
    };
    assert_eq!(
        liveness.open_authority(),
        Some(OpenAuthority::EventAttested)
    );

    let snapshot = snapshot_from(opened, ts(0));
    let frame = ts(20 * 60_000);
    let out = reclassify(vec![snapshot.clone()], frame, Window::Minutes(15));
    assert_eq!(
        out[0], snapshot,
        "an event-attested turn is bounded by the adapter's own liveness, not by `W`"
    );
    let (classification, tiled) = projections(snapshot, frame);
    assert_eq!(classification.state, SessionState::Running);
    assert!(classification.visible);
    assert!(tiled.contains(&"test:s1".to_string()));

    // The terminal arrives: nothing is open any more, so the session is an
    // ordinary closed one and `W` governs it again.
    let ended = expect_snapshot(
        machine
            .apply(ev(turn_ended_ok(), 20 * 60_000), now)
            .publication,
    );
    assert!(matches!(ended.attention, AttentionState::Idle { .. }));
    let (classification, tiled) = projections(snapshot_from(ended, ts(0)), frame);
    assert_eq!(classification.state, SessionState::Idle);
    assert!(!classification.visible);
    assert!(!tiled.contains(&"test:s1".to_string()));
}
