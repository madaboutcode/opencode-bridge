//! Quota-band data source (`tasks/2026-09-06-dashboard-quota-band.design.md`
//! §1) — a reader, not a poller of any usage API. OpenQuota (a separate
//! Tauri app, `~/ws/OpenQuota`) already polls every provider's OAuth usage
//! endpoint every 5 minutes and writes the result into its own SQLite
//! cache; this module opens that cache read-only and parses the JSON it
//! finds there. The dashboard never calls a usage API and never sees a
//! token or credential — reading someone else's already-fetched cache is
//! the whole reason this module exists instead of a `claude`/`codex`
//! adapter of its own. [`spawn_poller`] re-reads that cache every 30 s on
//! a background task and publishes the result on a `watch` channel; a
//! missing or unreadable file publishes `None`, which is the render side's
//! signal to hide the band entirely rather than show stale or empty data.

mod store;

// Foundation layer for the native-quota port
// (tasks/2026-09-06-dashboard-native-quota.design.md §6): the `Provider`
// trait and the provider-agnostic model types it and the scheduler trade
// in. `store.rs`/the types above are the code these will replace once
// concrete providers land — not removed yet so the current
// OpenQuota-cache-reading band keeps working until that cutover.
pub mod model;
pub mod provider;
// Concrete `Provider` implementations (T02: `ClaudeProvider`, first of
// three) — see `quota/providers/mod.rs`.
pub mod providers;
// Per-account fetch/backoff/pause state machine (T05) driving every
// discovered account's timer — works against `Provider` generically, never
// a concrete provider type. See `scheduler.rs`'s module doc comment.
pub mod scheduler;

#[cfg(test)]
#[path = "mod_tests.rs"]
mod tests;

use std::path::PathBuf;
use std::time::Duration;

use tokio::sync::watch;

pub use store::{read_all, QuotaError};

/// One quota window (`session` or `weekly`) from a provider's payload.
#[derive(Debug, Clone, PartialEq)]
pub struct QuotaWindow {
    pub used_percent: f32,
    /// `None` when `resetsAt` was present but didn't parse as RFC3339 —
    /// the window itself is still shown, just without a countdown.
    pub resets_at_ms: Option<i64>,
    /// The window's length in seconds (`periodSeconds` — 18000 for
    /// `session`, 604800 for `weekly`). `None` when the field was absent
    /// or `0` — opencode's `monthly` entry reports `0` for a window that
    /// isn't actually periodic, and a zero-length period would divide by
    /// zero when the render side turns it into a pace tick, so it's
    /// treated the same as "not present."
    pub period_seconds: Option<i64>,
}

/// One row of `provider_snapshots`, parsed. Only the fields the quota band
/// draws are kept; the payload's `usage`/`notices`/`valueMetrics` and
/// everything else are read and discarded.
#[derive(Debug, Clone, PartialEq)]
pub struct ProviderQuota {
    /// The `provider_snapshots.provider_id` primary key verbatim, e.g.
    /// `"codex@a53ea916"` for a second Codex account.
    pub provider_id: String,
    /// `provider_id` up to (not including) the first `@`, e.g. `"codex"`.
    pub provider: String,
    pub plan: Option<String>,
    pub session: Option<QuotaWindow>,
    pub weekly: Option<QuotaWindow>,
    pub refreshed_at_ms: i64,
    /// The account's own label from OpenQuota's `provider_account_records`
    /// table (its payload's `"label"` field), e.g. `"biztier"` for a
    /// second Codex account. `None` when the row is absent, its payload
    /// has no `label` (`{}` — an OpenQuota version that hasn't started
    /// writing one yet) or an empty one, or the table doesn't exist at
    /// all (an older OpenQuota) — every one of those is "no label,"
    /// never an error.
    pub label: Option<String>,
}

/// `$DASHBOARD_OPENQUOTA_DB` if set (any value, including empty — an empty
/// override is still an explicit choice to point at nothing meaningful,
/// not a signal to fall back), else OpenQuota's own macOS cache path under
/// `$HOME`. Returns `None` only when neither is available (`$HOME` unset
/// and no override) — that's the "no DB path at all" case, distinct from
/// "a path that turns out not to exist," which [`read_all`] reports as an
/// `Err` instead.
pub fn default_db_path() -> Option<PathBuf> {
    if let Ok(over) = std::env::var("DASHBOARD_OPENQUOTA_DB") {
        return Some(PathBuf::from(over));
    }
    let home = std::env::var_os("HOME")?;
    let mut path = PathBuf::from(home);
    path.push("Library/Application Support/io.github.deviffyy.openquota/openquota.db");
    Some(path)
}

/// Starts the background poller and returns the receiving end of the
/// channel it publishes on. The first read happens immediately (before
/// this function returns control to the caller's next line, though not
/// necessarily before the `watch` channel's initial `None` has been
/// observed — callers should treat the initial value as "not read yet"
/// and wait for the first change) rather than after the first `every`
/// tick, so the band doesn't sit hidden for the first 30 s of every
/// dashboard run for no reason.
pub fn spawn_poller(db: PathBuf, every: Duration) -> watch::Receiver<Option<Vec<ProviderQuota>>> {
    let (tx, rx) = watch::channel(None);
    tokio::spawn(async move {
        loop {
            // `read_all` opens a file and runs blocking SQLite I/O — never
            // call it directly on an async task. `spawn_blocking` runs it
            // on tokio's blocking thread pool instead, so a slow open
            // (e.g. lock contention with OpenQuota's own writer) can't
            // stall this runtime's other work. A `JoinError` (the blocking
            // task panicked) is treated the same as a read failure: `None`
            // published, band hides, loop keeps going.
            let db_for_read = db.clone();
            let result = tokio::task::spawn_blocking(move || read_all(&db_for_read).ok())
                .await
                .unwrap_or(None);
            // A closed receiver means the dashboard is shutting down or
            // never wired this up — either way, nothing left to publish
            // to, so stop the task instead of looping forever.
            if tx.send(result).is_err() {
                break;
            }
            tokio::time::sleep(every).await;
        }
    });
    rx
}
