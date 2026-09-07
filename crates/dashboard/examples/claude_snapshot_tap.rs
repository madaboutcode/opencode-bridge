//! Debug tap for the live Claude hook-proof phase (see
//! `tasks/2026-09-05-claude-dashboard-fable-fixes/deferred.md`).
//!
//! Runs the real ingress pipeline — `ClaudeListener` accepting hook
//! deliveries, `ClaudeAdapter` turning them into `SessionEvent`s — but
//! instead of handing those events to the TUI, prints each one as one JSON
//! line on stdout. This is the same domain model `mosaic` renders
//! (attention, current action, recent actions, ...), just before rendering
//! turns it into terminal text, so it is what to watch to confirm the
//! adapter derives the right state from a real `claude` process.
//!
//! Run with:
//!   DASHBOARD_CLAUDE_SOCKET=/tmp/claude-tap.sock \
//!     cargo run -p dashboard --example claude_snapshot_tap
//!
//! Then point a *scratch* Claude settings file's command hook at
//! `agentgrid claude-hook` with the same `DASHBOARD_CLAUDE_SOCKET` and run
//! `claude --settings <scratch-path>` — never the real `.claude/settings.json`.
//!
//! Do not point this at a real dashboard's own socket path while that
//! dashboard is running: binding removes any existing socket file at the
//! path first (the same "replace a stale socket" behavior `ClaudeListener`
//! always has), which would steal that dashboard's traffic.

use dashboard::adapter::HarnessAdapter;
use dashboard::claude::{ClaudeAdapter, ClaudeListener};

#[tokio::main]
async fn main() {
    let listener = match ClaudeListener::bind() {
        Ok(listener) => listener,
        Err(error) => {
            eprintln!("claude_snapshot_tap: bind failed ({})", error.as_str());
            std::process::exit(1);
        }
    };

    let (claude_tx, claude_adapter) = ClaudeAdapter::channel();
    let (event_tx, mut event_rx) = tokio::sync::mpsc::unbounded_channel();

    let _adapter_handle = Box::new(claude_adapter).run(event_tx);
    let _listener_handle = listener.run(claude_tx);

    eprintln!("claude_snapshot_tap: listening; one JSON line per SessionEvent follows");
    while let Some(event) = event_rx.recv().await {
        match serde_json::to_string(&event) {
            Ok(line) => println!("{line}"),
            Err(error) => eprintln!("claude_snapshot_tap: serialize failed: {error}"),
        }
    }
}
