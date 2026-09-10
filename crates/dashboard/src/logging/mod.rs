//! Two-tier debug/observability logging for `agentgrid`. See `DESIGN.md` in
//! this directory for the full policy (redaction, retention, correlation,
//! the sync-write tradeoff, and what is explicitly out of scope).
//!
//! CONTRACT: logging
//!
//! GUARANTEES:
//!   - Tier A (always on) writes one record per ingested raw frame/payload
//!     at the two raw entry points (opencode SSE frame, Claude hook JSON),
//!     plus one record at the mapper's unmapped-kind arm, one record at
//!     every early-return guard in the interpretation path that silently
//!     drops a frame (`log_dropped_frame`, naming the guard that fired —
//!     `DESIGN.md`'s standing rule), and one at each state-machine `apply`
//!     call site — key names only, never values (`redact.rs`). Ingress
//!     records are correlated by a per-process `event_id` (`next_event_id`)
//!     carried on a `tracing` span entered at ingress; `state_transition`
//!     records run later, on the consumer side of the event channel,
//!     outside that span (see `DESIGN.md`'s Correlation section), so they
//!     instead carry the session's opaque `SessionKey` for same-session
//!     correlation across time.
//!   - Tier B (`DASHBOARD_LOG_RAW=1`) additionally writes the full raw
//!     payload to a separate file, banner-prefixed on first creation.
//!   - Never writes to stdout/stderr — `agentgrid` owns the terminal's
//!     alternate screen during normal operation (`main.rs`'s CONTRACT).
//!   - Never lets a log write failure propagate into event processing or
//!     panic the process (`writer.rs`'s failure-handling contract).
//!
//! EXPECTS:
//!   - `init()` is called at most once per process, before any TUI/terminal
//!     setup or async runtime work, so Tier A/B are ready before the first
//!     event this process will ever ingest.
//!
//! DOES NOT:
//!   - Fix the mapper's unmapped-kind gap (`mapper.rs`'s `_ => return None`
//!     arm) — only makes it observable.
//!   - Provide metrics, distributed tracing, or a log viewer (see
//!     `DESIGN.md`'s explicit out-of-scope list).

mod redact;
mod writer;

pub use redact::{summarize_payload_keys, KeyList, PayloadKeySummary};

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;
use tracing_subscriber::{fmt, EnvFilter, Layer, Registry};

use writer::RotatingWriter;

/// Override for the log directory (matches this codebase's `DASHBOARD_*`
/// convention — see `DASHBOARD_ICONS` in `main.rs`, `DASHBOARD_CLAUDE_SOCKET`
/// in `claude/hook.rs`). Default: `$HOME/.local/state/agentgrid`.
pub const LOG_DIR_ENV_VAR: &str = "DASHBOARD_LOG_DIR";

/// Opt-in Tier B raw payload capture. Off unless set to exactly `"1"`.
pub const LOG_RAW_ENV_VAR: &str = "DASHBOARD_LOG_RAW";

pub const TIER_A_FILE_NAME: &str = "agentgrid.log";
pub const TIER_B_FILE_NAME: &str = "agentgrid-raw.log";

/// Retention cap for both tiers (`DESIGN.md`): 10 MiB per file, 3 files
/// total (the live file plus two rolled-over generations).
pub const MAX_LOG_FILE_BYTES: u64 = 10 * 1024 * 1024;
pub const MAX_LOG_FILES: usize = 3;

/// Written once as the raw file's first line when this process is the one
/// that creates it (`DESIGN.md`: "written once, at logger init, if the file
/// is newly created").
pub const RAW_BANNER: &str = "# agentgrid raw capture — may contain file contents, paths, or secrets from tool payloads. Local debugging only. Do not share this file.";

/// Tier A records are emitted under this target; the Tier A layer accepts
/// only this target so an incidental future `tracing` call elsewhere in the
/// crate cannot leak into this file unlabeled.
pub const TIER_A_TARGET: &str = "agentgrid_log::tier_a";
/// Tier B raw-payload records are emitted under this target, routed only to
/// the raw file, never duplicated into the Tier A file.
pub const TIER_B_TARGET: &str = "agentgrid_log::tier_b_raw";

static EVENT_ID: AtomicU64 = AtomicU64::new(0);
static RAW_ENABLED: AtomicBool = AtomicBool::new(false);

/// The next `event_id` in this process's lifetime — one per ingested raw
/// frame/payload (never per canonical event or per state transition; those
/// share the same id via the ingress span, `DESIGN.md`'s correlation rule).
/// Starts at 1 so `0` can be used as an "unset" sentinel if ever needed.
pub fn next_event_id() -> u64 {
    EVENT_ID.fetch_add(1, Ordering::Relaxed) + 1
}

/// Whether Tier B raw payload capture is active for this process. Call
/// sites should check this before doing any work to serialize a raw
/// payload, rather than relying solely on `tracing`'s own interest-caching
/// to skip the argument evaluation.
pub fn raw_capture_enabled() -> bool {
    RAW_ENABLED.load(Ordering::Relaxed)
}

/// Initializes Tier A (always) and Tier B (opt-in) logging for this
/// process. Must be called once, before any other startup work — see the
/// module CONTRACT's EXPECTS. Never panics and never returns an error: a
/// directory that cannot be created, or a global subscriber that is already
/// set, leaves logging off for this process rather than blocking startup
/// (logging must never take down the dashboard).
pub fn init() {
    let dir = resolve_log_dir();
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }

    let raw_requested = std::env::var(LOG_RAW_ENV_VAR)
        .map(|v| v == "1")
        .unwrap_or(false);

    let tier_a_path = dir.join(TIER_A_FILE_NAME);
    let tier_a_writer = RotatingWriter::new(tier_a_path, MAX_LOG_FILE_BYTES, MAX_LOG_FILES);
    let tier_a_layer = fmt::layer()
        .with_writer(tier_a_writer.clone())
        .with_ansi(false)
        .with_target(false)
        // Spans are always let through regardless of target: the ingress
        // span's event_id/source/session_id fields must remain visible to
        // this layer's formatter for every descendant event, even though
        // only TIER_A_TARGET *events* are actually printed as log lines.
        .with_filter(tracing_subscriber::filter::filter_fn(|meta| {
            meta.is_span() || meta.target() == TIER_A_TARGET
        }));

    let mut layers: Vec<Box<dyn Layer<Registry> + Send + Sync>> = vec![Box::new(tier_a_layer)];

    if raw_requested {
        let raw_path = dir.join(TIER_B_FILE_NAME);
        let raw_is_new = !raw_path.exists();
        let raw_writer = RotatingWriter::new(raw_path, MAX_LOG_FILE_BYTES, MAX_LOG_FILES);
        if raw_is_new {
            // Best-effort: if this fails, the writer's own disable-on-error
            // path already applies to every subsequent write too.
            let mut banner_writer = raw_writer.clone();
            use std::io::Write as _;
            let _ = banner_writer.write_all(RAW_BANNER.as_bytes());
        }
        let raw_layer = fmt::layer()
            .with_writer(raw_writer)
            .with_ansi(false)
            .with_target(false)
            .with_filter(tracing_subscriber::filter::filter_fn(|meta| {
                meta.is_span() || meta.target() == TIER_B_TARGET
            }));
        layers.push(Box::new(raw_layer));
        RAW_ENABLED.store(true, Ordering::Relaxed);
    }

    // Ad hoc dev visibility (RUST_LOG): additive only, never a substitute
    // for Tier A — Tier A's own layer above has no dependency on this
    // variable at all. Written to the Tier A file since nothing may go to
    // stdout/stderr while the TUI owns the terminal.
    if std::env::var("RUST_LOG").is_ok() {
        let dev_layer = fmt::layer()
            .with_writer(tier_a_writer)
            .with_ansi(false)
            .with_filter(EnvFilter::from_default_env());
        layers.push(Box::new(dev_layer));
    }

    // A subscriber already set (e.g. a second `init()` call) is treated the
    // same as any other logging-unavailable case: silently do nothing.
    let _ = tracing_subscriber::registry().with(layers).try_init();
}

/// Tier A ingress record for one raw frame/payload: kind string, byte size,
/// and the redacted key-name summary (`redact::summarize_payload_keys`) —
/// never the payload's values. Call from inside the ingress span so
/// `event_id`/`source`/`session_id` are attached automatically.
pub fn log_ingress(kind: &str, byte_size: usize, payload: &serde_json::Value) {
    let keys = summarize_payload_keys(payload);
    tracing::info!(target: TIER_A_TARGET, kind, byte_size, %keys, "raw_ingress");
}

/// Tier B raw payload capture: the entire raw text, unredacted. A no-op
/// unless [`raw_capture_enabled`] — checked here (not left solely to
/// `tracing`'s own interest-caching) so a caller never pays to format a
/// large payload when raw capture is off.
pub fn log_raw_payload(kind: &str, raw: &str) {
    if !raw_capture_enabled() {
        return;
    }
    tracing::info!(target: TIER_B_TARGET, kind, payload = raw, "raw_payload_capture");
}

/// The mapper's unmapped-kind record (`opencode/mapper.rs`'s `map_sse_kind`
/// `_ => return None` arm) — the single highest-value line in this whole
/// module: an opencode event kind with no canonical mapping at all is
/// otherwise silently dropped with no trace.
pub fn log_unmapped_kind(kind: &str) {
    tracing::warn!(target: TIER_A_TARGET, kind, "unmapped_kind");
}

/// One record for a raw frame dropped by an early-return guard in the
/// interpretation path, before kind-based interpretation ever runs
/// (`DESIGN.md`'s standing rule: every early return in the interpretation
/// path emits a drop record naming the guard). `guard` is always a fixed,
/// short identifier for the failing check (e.g. `"missing_seq"`) — never a
/// value read from the payload.
pub fn log_dropped_frame(guard: &str, kind: &str) {
    tracing::warn!(target: TIER_A_TARGET, guard, kind, "frame_dropped");
}

/// One category-only diagnostic from a harness adapter's receive/dispatch
/// path — the listener accept/decode loop, or the per-envelope/per-tick
/// dispatch loop that hands a decoded record to the mapper. Both previously
/// had their own private `log_category`/`eprintln!` straight to stderr
/// (invisible in production: `agentgrid` owns the terminal while it holds
/// the alternate screen), which violated this module's own standing rule
/// that every early-return guard in the interpretation path emits a drop
/// record. `category` is always a fixed, short identifier, never a payload
/// value — the same discipline as [`log_dropped_frame`], one level further
/// down the pipeline (after decode, at dispatch, rather than at parse).
pub fn log_receive_drop(category: &str) {
    tracing::warn!(target: TIER_A_TARGET, category, "receive_drop");
}

/// One `PermissionLane` accept/drop decision (`opencode/mapper_permission.rs`)
/// — every decision that state machine returns is logged, not just the
/// drops, per its own contract. `decision` is a fixed label (`"opened"`,
/// `"retired"`, `"tracked"`, `"noop"`, `"capped"`, ...); `kind` is the
/// triggering wire event kind or a fixed label for a non-SSE trigger.
pub fn log_permission_decision(decision: &str, kind: &str) {
    tracing::info!(target: TIER_A_TARGET, decision, kind, "permission_lane_decision");
}

/// One state-machine decision record: which session's machine ran, the
/// input `CanonicalEvent`'s kind, and the resulting `Transition`'s
/// publication outcome. `session_key` is logged via its `Debug` form
/// (`SessionKey`'s opaque numeric token) rather than a harness-native id —
/// `session_state::registry` (this call's only caller) is deliberately
/// harness-agnostic and never holds the native id (`registry.rs`'s own
/// module doc: "knows nothing about wire formats... or which harness a
/// session came from"), so this record can't and shouldn't name it. The
/// opaque key still lets every `state_transition` line for one session be
/// grepped together and read in order — the correlation this record was
/// missing — even though it won't textually match the `session_id` on that
/// session's `ingress` span lines (see `DESIGN.md`'s Correlation section).
/// `event_kind`/`publication` stay variant-name-only (never inner field
/// contents) via [`debug_variant_name`].
pub fn log_transition<S: std::fmt::Debug, K: std::fmt::Debug, P: std::fmt::Debug>(
    session_key: &S,
    event_kind: &K,
    publication: &P,
) {
    let event_kind = debug_variant_name(event_kind);
    let publication = debug_variant_name(publication);
    tracing::info!(target: TIER_A_TARGET, ?session_key, event_kind, publication, "state_transition");
}

/// One heartbeat-lane republish record (`session_state::publication::
/// heartbeat_tick_inner` — shared by both harnesses' 30s heartbeat lanes).
/// This path re-publishes a session's already-cached projection with a
/// fresh `freshness_at` timestamp *without* running it through
/// `SessionRegistry::apply`/[`log_transition`] — a session whose turn never
/// formally closes gets re-stamped "fresh" here forever, with no trace,
/// which is exactly the failure mode this record exists to make visible.
/// `since_last_publication` is how long it has been, in whole
/// milliseconds, since this session's last publication of any kind (real or
/// heartbeat) — the nearest cheaply-available proxy for staleness at this
/// call site; a reader distinguishes a genuinely stale run from a fresh one
/// by how many consecutive `heartbeat_republish` records separate the last
/// `state_transition` line for the same `session_key` from now.
pub fn log_heartbeat_republish<S: std::fmt::Debug>(
    session_key: &S,
    since_last_publication: std::time::Duration,
) {
    let since_last_publication_ms = since_last_publication.as_millis() as u64;
    tracing::info!(
        target: TIER_A_TARGET,
        ?session_key,
        since_last_publication_ms,
        "heartbeat_republish"
    );
}

/// Reduces a `Debug`-formatted enum value to just its variant name, by
/// truncating at the first delimiter a struct/tuple variant's fields would
/// start with. Used to log "which case fired" without risking that a
/// variant's inner fields (which may carry content) reach the log.
fn debug_variant_name<T: std::fmt::Debug>(value: &T) -> String {
    let full = format!("{value:?}");
    let end = full.find(['{', '(', ' ']).unwrap_or(full.len());
    full[..end].to_string()
}

/// Resolves the log directory: [`LOG_DIR_ENV_VAR`] override, else
/// `$HOME/.local/state/agentgrid` (mirrors `claude::hook::claude_socket_
/// path`'s precedence style), else `.` as a last-resort fallback so a
/// missing `HOME` cannot prevent startup.
fn resolve_log_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os(LOG_DIR_ENV_VAR) {
        let dir = PathBuf::from(dir);
        if !dir.as_os_str().is_empty() {
            return dir;
        }
    }
    if let Some(home) = std::env::var_os("HOME") {
        let home = PathBuf::from(home);
        if !home.as_os_str().is_empty() {
            return home.join(".local/state/agentgrid");
        }
    }
    PathBuf::from(".")
}

#[cfg(test)]
#[path = "mod_tests.rs"]
mod tests;
