//! T01b dismissal regression (`tasks/2026-09-10-liveness-lease/contracts/
//! T01b-heartbeat-liveness-wiring.md`): a dismissed session
//! (`interactions.md` R7.2) whose lease expires and receives the corrective
//! publication must stay dismissed. Driven through `crate::shell::app::App`'s
//! real public API (`App::new`, `apply_events`, `handle_action`, `render`)
//! and the real `crate::adapter_identity::materialize_publication` — never a
//! hand-rolled equivalent of `shell::app`'s private `differs_ignoring_
//! last_updated`/`dismissed`/`last_order`. Because those are private to
//! `shell::app`, the outcome is observed through actual rendered output
//! (`ratatui::backend::TestBackend`), the pattern `shell/app_tests.rs`'s own
//! tests use (e.g. `render_without_health_receiver_omits_health_group`).

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Instant;

use ratatui::backend::TestBackend;
use ratatui::Terminal as RTerminal;

use crate::adapter::SessionEvent;
use crate::adapter_identity::{materialize_publication, SessionIdentity};
use crate::session_state::events::{CanonicalEvent, CanonicalEventKind, Descriptor, EventCause};
use crate::session_state::machine::HEARTBEAT_INTERVAL;
use crate::session_state::publication::{
    PublicationOutput, PublicationShell, PublicationSink, SinkClosed,
};
use crate::session_state::registry::SessionRegistry;
use crate::session_state::SessionKey;
use crate::shell::app::App;
use crate::shell::keys::Action;
use crate::shell::nav::Direction;
use crate::snapshot::{HarnessKind, ProjectId, SessionId, Timestamp};

/// Mirrors `machine::MAX_LIFETIME_MILLIS` (10 min, lowered from 45 under
/// containment — `tasks/2026-09-14-invariant-rebuild/design.md`) — private
/// to `machine.rs`/its own test submodule; this file only reaches
/// `machine.rs`'s public surface, so it restates the literal value.
const MAX_LIFETIME_MILLIS: i64 = 10 * 60 * 1000;

/// A `PublicationSink` that records every enqueued output into a handle the
/// test keeps a separate clone of — `PublicationShell`'s own `sink` field is
/// private to `session_state::publication` and this test lives outside that
/// module tree, so it cannot reach `shell.sink` the way `publication_tests.
/// rs`'s `MockSink` does.
#[derive(Debug, Default, Clone)]
struct CollectingSink {
    outputs: Rc<RefCell<Vec<PublicationOutput>>>,
}

impl PublicationSink for CollectingSink {
    fn enqueue(&mut self, output: PublicationOutput) -> Result<(), SinkClosed> {
        self.outputs.borrow_mut().push(output);
        Ok(())
    }
}

fn ts(ms: i64) -> Timestamp {
    Timestamp::from_epoch_millis(ms)
}

fn turn_started(target: SessionKey, at: i64) -> CanonicalEvent {
    CanonicalEvent {
        target,
        observed_at: ts(at),
        cause: EventCause::ExternalEvent,
        kind: CanonicalEventKind::TurnStarted,
        turn_epoch: 0,
    }
}

fn buffer_text(term: &RTerminal<TestBackend>) -> String {
    let buf = term.backend().buffer();
    let area = buf.area();
    (0..area.height)
        .flat_map(|y| (0..area.width).map(move |x| (x, y)))
        .map(|(x, y)| buf[(x, y)].symbol())
        .collect()
}

#[test]
fn a_dismissed_session_stays_dismissed_through_its_corrective_expiry_publication() {
    const MARKER: &str = "dismiss-marker-t01b";

    let mut registry = SessionRegistry::new();
    let sink = CollectingSink::default();
    let mut shell = PublicationShell::new(sink.clone());
    let descriptor = Descriptor {
        wire_title: Some(MARKER.to_string()),
    };
    let key = registry
        .admit(descriptor, ts(0), Some(MAX_LIFETIME_MILLIS))
        .unwrap();
    let t0 = Instant::now();

    // A turn opens, then the session goes fully silent -- no further real
    // events reach apply() at all.
    shell
        .apply_and_publish(&mut registry, turn_started(key, 1), t0)
        .unwrap();

    // One normal heartbeat republish while still eligible, so the
    // corrective publication (below) has a predecessor whose `last_updated`
    // actually differs from it -- the real-world shape of this regression,
    // not a degenerate case where both happen to already coincide.
    let mid_tick = t0 + HEARTBEAT_INTERVAL;
    shell
        .heartbeat_tick(&registry, mid_tick, ts(1 + MAX_LIFETIME_MILLIS - 1))
        .unwrap();

    let identities: HashMap<SessionKey, SessionIdentity> = HashMap::from([(
        key,
        SessionIdentity {
            session_id: SessionId::new(HarnessKind("test"), "dismiss-target"),
            parent_id: None,
            project_id: ProjectId::from_canonical(PathBuf::from("/tmp/proj")),
        },
    )]);

    let mut app = App::new();
    for output in sink.outputs.borrow().iter() {
        let event = materialize_publication(&identities, output).unwrap();
        app.apply_events(vec![event], ts(2));
    }

    // Render close to the events' own timestamps (well within the default
    // active window) so window-based staleness never confounds this test —
    // the property under test is the dismissal mechanism alone, not R3.4's
    // separate window-eviction behavior.
    let mut term = RTerminal::new(TestBackend::new(150, 24)).unwrap();
    term.draw(|f| app.render(f, ts(2))).unwrap();
    assert!(
        buffer_text(&term).contains(MARKER),
        "the session must render before dismissal"
    );

    app.handle_action(Action::Nav(Direction::Next));
    app.handle_action(Action::CloseSelected);
    term.draw(|f| app.render(f, ts(2))).unwrap();
    assert!(
        !buffer_text(&term).contains(MARKER),
        "dismissed right after x"
    );

    // Drive the lease all the way to genuine expiry through the real
    // republish path: a heartbeat tick past MAX_LIFETIME, with no
    // intervening real event.
    let expiry_tick = mid_tick + HEARTBEAT_INTERVAL;
    let expiry_heartbeat_at = ts(1 + MAX_LIFETIME_MILLIS + 1);
    let fired = shell
        .heartbeat_tick(&registry, expiry_tick, expiry_heartbeat_at)
        .unwrap();
    assert_eq!(fired, vec![key], "the corrective publication must fire");

    let corrective_output = sink.outputs.borrow().last().unwrap().clone();
    let corrective_event = materialize_publication(&identities, &corrective_output).unwrap();
    assert!(
        matches!(&corrective_event, SessionEvent::Snapshot(_)),
        "the corrective publication must materialize into a Snapshot, not a Gone"
    );
    app.apply_events(vec![corrective_event], ts(2));

    term.draw(|f| app.render(f, ts(2))).unwrap();
    assert!(
        !buffer_text(&term).contains(MARKER),
        "a dismissed tile must stay dismissed through its lease's corrective expiry publication"
    );
}
