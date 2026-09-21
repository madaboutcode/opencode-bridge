//! Reusable raw-event capture harness for a running `opencode2 service`
//! (companion to `dev/hook-capture/claude/` on the Claude side).
//!
//! Pairs against the real service (`opencode2 pair`, same as `dashboard`
//! and `opencode-bridge` do) and dumps every `/api/event` SSE frame's
//! *complete* envelope — untouched, via `sse::Event::data`, which already
//! holds the raw decoded JSON rather than a narrowed struct — as one JSON
//! line to a capture file, each prefixed with a wall-clock timestamp. Also
//! writes one-shot REST snapshots (`list_sessions`/`list_models`/
//! `list_agents`) at startup for cross-reference.
//!
//! This intentionally does not interpret `kind`/`data` beyond what
//! `sse::Event` already exposes — the point is trustworthy raw evidence
//! for "does this event exist / what does its payload actually contain,"
//! not adapter behavior (see `dashboard`'s own `examples/
//! claude_snapshot_tap.rs` for that side of the pairing on the Claude
//! adapter).
//!
//! Run with `opencode2 service start` already running, then:
//!   cargo run -p opencode-client --example raw_event_tap -- <capture-dir>
//!
//! Writes:
//!   <capture-dir>/sessions.json
//!   <capture-dir>/models.json
//!   <capture-dir>/agents.json
//!   <capture-dir>/events.jsonl   (one line per SSE frame, streamed live)
//!
//! Ctrl-C to stop; the event stream runs until interrupted or the server
//! closes it.

use std::fs::{self, File};
use std::io::Write;
use std::path::PathBuf;
use std::time::Duration;

use opencode_client::sse::EventStream;
use opencode_client::{pair, resolve_bin, Client};

fn main() {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("current-thread tokio runtime should build");
    rt.block_on(run());
}

async fn run() {
    let capture_dir = match std::env::args().nth(1) {
        Some(dir) => PathBuf::from(dir),
        None => {
            eprintln!("usage: raw_event_tap <capture-dir>");
            std::process::exit(2);
        }
    };
    if let Err(e) = fs::create_dir_all(&capture_dir) {
        eprintln!("raw_event_tap: cannot create {capture_dir:?}: {e}");
        std::process::exit(1);
    }

    let bin = resolve_bin();
    let creds = match pair(&bin).await {
        Ok(creds) => creds,
        Err(e) => {
            eprintln!("raw_event_tap: pair failed (is `opencode2 service start` running?): {e}");
            std::process::exit(1);
        }
    };
    let client = Client::new(bin, creds);

    write_snapshot(&capture_dir, "sessions.txt", client.list_sessions().await);
    write_snapshot(&capture_dir, "models.txt", client.list_models().await);
    write_snapshot(&capture_dir, "agents.txt", client.list_agents().await);

    let resp = match client.events().await {
        Ok(resp) => resp,
        Err(e) => {
            eprintln!("raw_event_tap: opening /event stream failed: {e}");
            std::process::exit(1);
        }
    };
    let mut stream = EventStream::new(resp);

    let events_path = capture_dir.join("events.jsonl");
    let mut out = match File::create(&events_path) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("raw_event_tap: cannot create {events_path:?}: {e}");
            std::process::exit(1);
        }
    };

    eprintln!("raw_event_tap: streaming raw events to {events_path:?} (Ctrl-C to stop)");
    loop {
        match stream.next(Duration::from_secs(300)).await {
            Ok(Some(Ok(event))) => {
                let stamp = now_iso8601();
                let line = serde_json::json!({
                    "captured_at": stamp,
                    "kind": event.kind,
                    "session_id": event.session_id,
                    "seq": event.seq,
                    "envelope": event.data,
                });
                if let Err(e) = writeln!(out, "{line}") {
                    eprintln!("raw_event_tap: write failed: {e}");
                    break;
                }
                let _ = out.flush();
            }
            Ok(Some(Err(parse_error))) => {
                eprintln!("raw_event_tap: frame failed to parse as JSON: {parse_error}");
            }
            Ok(None) => {
                eprintln!("raw_event_tap: server closed the stream");
                break;
            }
            Err(e) => {
                eprintln!("raw_event_tap: stream error: {e}");
                break;
            }
        }
    }
}

// These come back as the client's own typed structs (Debug + Deserialize
// only, no Serialize -- consistent with this crate's "callers don't parse
// opencode responses" convention), so this writes pretty-Debug text, not
// JSON. It's a convenience cross-reference snapshot, not raw wire
// evidence -- the SSE stream below is the raw side of this harness.
fn write_snapshot<T: std::fmt::Debug>(
    capture_dir: &std::path::Path,
    filename: &str,
    result: opencode_client::Result<T>,
) {
    let path = capture_dir.join(filename);
    match result {
        Ok(value) => {
            if let Err(e) = fs::write(&path, format!("{value:#?}\n")) {
                eprintln!("raw_event_tap: cannot write {path:?}: {e}");
            } else {
                eprintln!("raw_event_tap: wrote {path:?}");
            }
        }
        Err(e) => eprintln!("raw_event_tap: skipping {filename} (fetch failed: {e})"),
    }
}

fn now_iso8601() -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    format!("{}.{:09}", now.as_secs(), now.subsec_nanos())
}
