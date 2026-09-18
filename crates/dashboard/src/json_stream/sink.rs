//! Owns stdout for `agentgrid --json` (R2/R45): the only writer to stdout
//! anywhere in this crate — every other output path (adapters, `main.rs`
//! error reporting) writes to stderr, so nothing else can interleave with
//! this module's own line. [`run`] is the json_stream event-loop skeleton
//! for M1's scope: drain whatever `SessionEvent`s the adapter setup
//! `main.rs` already performed for the TUI path has produced, emit exactly
//! one snapshot line, then wait for SIGINT and exit 0. Change detection,
//! repeated emission, and the shutdown record are later milestones' jobs
//! (`tasks/2026-09-18-agentgrid-json-state-stream/contracts/
//! T02-json-cli-wiring-and-first-snapshot.md` Acceptance).
//!
//! CONTRACT: json_stream::sink (requirements R2-R4, R7, R13, R45)
//!
//! GUARANTEES:
//!   - [`run`] writes exactly one JSON line to stdout, flushed immediately
//!     after the write (R4) — a consumer reading line-by-line never blocks
//!     on a buffered partial write.
//!   - Nothing but that one JSON line ever reaches stdout (R2, R45); every
//!     diagnostic this module could emit goes to stderr, never stdout.
//!   - [`run`] returns `Ok(())` on SIGINT — `main.rs`'s existing
//!     `Ok(()) => ExitCode::SUCCESS` handling (unchanged from the TUI
//!     path) turns that into exit code 0. No shutdown record is emitted
//!     (a later milestone's job, not an oversight here).
//!
//! EXPECTS:
//!   - Callers pass the same `rx`/`health_rx` `main.rs` already wires for
//!     the TUI path, already past opencode2 pairing and adapter startup —
//!     this function performs no discovery or pairing of its own (R50's
//!     "no shortcut, no separate discovery mechanism").

use std::io::{self, Write};
use std::time::Instant;

use tokio::sync::mpsc::UnboundedReceiver;

use crate::adapter::SessionEvent;
use crate::health::{HealthReceiver, HealthSnapshot};
use crate::json_stream::dto::{build_snapshot, SnapshotRecord};
use crate::shell::live::LiveState;
use crate::shell::window::WindowState;
use crate::snapshot::Timestamp;

/// M1's json_stream entry point. `agentgrid_version` is `main.rs`'s own
/// `env!("CARGO_PKG_VERSION")` (R13).
pub async fn run(
    mut rx: UnboundedReceiver<SessionEvent>,
    health_rx: HealthReceiver,
    agentgrid_version: &str,
) -> io::Result<()> {
    let record = build_first_snapshot(&mut rx, &health_rx, agentgrid_version);

    let stdout = io::stdout();
    let mut handle = stdout.lock();
    write_line(&mut handle, &record)?;
    drop(handle);

    tokio::signal::ctrl_c().await?;
    Ok(())
}

/// Builds the one `sequence=1` snapshot record M1 emits: drains whatever
/// `SessionEvent`s have already arrived on `rx` into a fresh [`LiveState`]
/// (its own `apply_events` does the same claim-batch naming wiring the TUI
/// path relies on — `dto`'s own `EXPECTS`), reads the latest health
/// observation, and defers every classification/layout judgment to
/// [`build_snapshot`] (R41 — this function never reimplements them).
/// Window defaults to [`WindowState`]'s own default (15 minutes) — M1
/// carries no `--window` flag.
fn build_first_snapshot(
    rx: &mut UnboundedReceiver<SessionEvent>,
    health_rx: &HealthReceiver,
    agentgrid_version: &str,
) -> SnapshotRecord {
    let mut live = LiveState::new();
    live.apply_events(drain(rx));

    let now = Timestamp::now();
    let raw_health = *health_rx.borrow();
    let health = HealthSnapshot::derive(&raw_health, Instant::now());
    let window = WindowState::new().as_window();

    build_snapshot(
        live.snapshots(),
        live.naming(),
        window,
        &health,
        now,
        1,
        agentgrid_version,
    )
}

/// Serializes `record` as one JSON line, terminated by `\n` and flushed —
/// generic over `Write` so the "exactly one flushed line" discipline is
/// unit-testable against an in-memory buffer without a real stdout handle.
fn write_line<W: Write>(writer: &mut W, record: &SnapshotRecord) -> io::Result<()> {
    serde_json::to_writer(&mut *writer, record).map_err(io::Error::other)?;
    writer.write_all(b"\n")?;
    writer.flush()
}

/// Non-blocking drain of whatever `SessionEvent`s have already arrived on
/// `rx`. Mirrors `shell::app`'s own private `drain` helper — that one
/// isn't reusable from here (private fn in a `must not touch` module), and
/// the loop itself carries no classification/layout judgment for R41 to
/// apply to.
fn drain(rx: &mut UnboundedReceiver<SessionEvent>) -> Vec<SessionEvent> {
    let mut events = Vec::new();
    while let Ok(event) = rx.try_recv() {
        events.push(event);
    }
    events
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::health::health_channel;
    use crate::snapshot::{AttentionState, HarnessKind, ProjectId, SessionId, SessionSnapshot};
    use std::path::PathBuf;

    const OPENCODE: HarnessKind = HarnessKind("opencode");

    fn fixture_snapshot(id: &str) -> SessionSnapshot {
        SessionSnapshot {
            session_id: SessionId::new(OPENCODE, id),
            project_id: ProjectId::from_canonical(PathBuf::from("/tmp/proj")),
            parent_id: None,
            attention: AttentionState::running_at(Timestamp::from_epoch_millis(900_000)),
            current_action: None,
            wire_title: None,
            model: None,
            usage: None,
            final_assistant_text: None,
            last_user_prompt: None,
            files_touched: vec![],
            recent_actions: vec![],
            created_at: Timestamp::from_epoch_millis(800_000),
            last_updated: Timestamp::from_epoch_millis(900_000),
        }
    }

    /// Proves the drain -> `LiveState` -> `build_snapshot` plumbing this
    /// module owns actually runs: deleting `build_first_snapshot`'s body
    /// (or wiring it to an empty `LiveState`) would make this fail, unlike
    /// a test that only re-checks `dto`'s own mapping (already covered in
    /// `dto.rs`).
    #[test]
    fn build_first_snapshot_reflects_events_already_on_the_channel() {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        tx.send(SessionEvent::Snapshot(Box::new(fixture_snapshot("a"))))
            .unwrap();
        tx.send(SessionEvent::Snapshot(Box::new(fixture_snapshot("b"))))
            .unwrap();
        let (_opencode_reporter, _claude_reporter, health_rx) = health_channel();

        let record = build_first_snapshot(&mut rx, &health_rx, "0.1.0-test");

        assert_eq!(record.schema_version, 1);
        assert_eq!(record.record_type, "snapshot");
        assert_eq!(record.sequence, 1);
        assert_eq!(record.agentgrid_version, "0.1.0-test");
        assert_eq!(record.inventory.sessions.len(), 2);
    }

    /// R7: zero events on the channel is a valid, complete result — not a
    /// panic or an empty-vs-error distinction this function has to make.
    #[test]
    fn build_first_snapshot_with_no_events_is_a_valid_empty_snapshot() {
        let (_tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<SessionEvent>();
        let (_opencode_reporter, _claude_reporter, health_rx) = health_channel();

        let record = build_first_snapshot(&mut rx, &health_rx, "0.1.0-test");

        assert!(record.inventory.sessions.is_empty());
        assert!(record.layout.projects.is_empty());
    }

    /// R2/R45/R4: exactly one flushed, newline-terminated JSON line — the
    /// discipline `write_line` owns, proven against a buffer deleting the
    /// trailing `write_all(b"\n")` or double-writing would fail.
    #[test]
    fn write_line_emits_exactly_one_flushed_json_line() {
        let (mut rx, health_rx) = (
            tokio::sync::mpsc::unbounded_channel::<SessionEvent>().1,
            health_channel().2,
        );
        let record = build_first_snapshot(&mut rx, &health_rx, "0.1.0-test");

        let mut buf = Vec::new();
        write_line(&mut buf, &record).expect("write to an in-memory buffer never fails");

        let text = String::from_utf8(buf).expect("output is valid UTF-8");
        assert_eq!(text.matches('\n').count(), 1, "exactly one line");
        assert!(text.ends_with('\n'), "newline-terminated");
        let value: serde_json::Value =
            serde_json::from_str(text.trim_end()).expect("the line is valid JSON");
        assert_eq!(value["schema_version"], 1);
        assert_eq!(value["type"], "snapshot");
    }
}
