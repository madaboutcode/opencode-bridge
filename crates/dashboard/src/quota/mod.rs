//! Native quota integration: construct the registered providers, perform the
//! one startup discovery pass, and hand the discovered accounts to the
//! provider-neutral scheduler. The scheduler owns asynchronous usage polling
//! and publishes render-ready snapshots on a `watch` channel, and also
//! exposes an `mpsc` sender the shell uses to trigger a full manual
//! re-discover-and-refetch mid-session (`r` key,
//! `docs/specs/dashboard/interactions.md` R8.2).

pub mod model;
pub mod provider;
pub mod providers;
pub mod scheduler;

use std::sync::Arc;

use chrono::Utc;
use tokio::sync::{mpsc, watch};

/// Constructs the in-scope native providers, discovers their accounts once at
/// startup, and starts T05's scheduler with the resulting states. Returns the
/// scheduler's snapshot receiver alongside its manual-refresh trigger sender.
///
/// Skips whichever providers `DASHBOARD_DISABLE_QUOTA` names (see
/// [`disabled_providers`]) — `ClaudeProvider::discover` blocks indefinitely
/// on macOS when its Keychain read hits an access prompt with nothing there
/// to answer it, a real hang for CI/tests that launch the plain TUI path,
/// not just an inconvenience.
pub async fn spawn_native_poller() -> (
    watch::Receiver<Vec<model::AccountQuota>>,
    mpsc::UnboundedSender<()>,
) {
    use provider::Provider;
    use providers::claude::ClaudeProvider;
    use providers::codex::CodexProvider;
    use providers::opencode::OpenCodeGoProvider;
    use scheduler::Scheduler;

    let disabled = disabled_providers();
    let mut providers: Vec<Arc<dyn Provider + Send + Sync>> = Vec::new();
    if !disabled.contains("claude") {
        providers.push(Arc::new(ClaudeProvider::default()));
    }
    if !disabled.contains("codex") {
        providers.push(Arc::new(CodexProvider::default()));
    }
    if !disabled.contains("opencode-go") {
        providers.push(Arc::new(OpenCodeGoProvider::default()));
    }

    let scheduler = Scheduler::new(providers);
    let states = scheduler.discover_all(Utc::now()).await;
    scheduler.spawn(states)
}

/// `DASHBOARD_DISABLE_QUOTA` — a comma-separated list of provider ids
/// (`claude`, `codex`, `opencode-go`), or `all`/`*` for every provider.
/// Unset or empty disables nothing (production default unchanged).
fn disabled_providers() -> std::collections::HashSet<String> {
    match std::env::var("DASHBOARD_DISABLE_QUOTA") {
        Ok(value) => parse_disabled(&value),
        Err(_) => std::collections::HashSet::new(),
    }
}

/// Pure parsing, split out from [`disabled_providers`] so tests exercise it
/// directly instead of mutating the process-global `DASHBOARD_DISABLE_QUOTA`
/// env var — `cargo test`'s default parallelism makes set/remove-var races
/// a genuine, intermittent test failure, not a hypothetical one.
fn parse_disabled(value: &str) -> std::collections::HashSet<String> {
    if value.trim().eq_ignore_ascii_case("all") || value.trim() == "*" {
        return ["claude", "codex", "opencode-go"]
            .into_iter()
            .map(String::from)
            .collect();
    }
    value
        .split(',')
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .collect()
}

#[cfg(test)]
mod disable_tests {
    use super::parse_disabled;

    #[test]
    fn empty_disables_nothing() {
        assert!(parse_disabled("").is_empty());
    }

    #[test]
    fn comma_list_names_exact_providers() {
        let disabled = parse_disabled("claude, codex");
        assert!(disabled.contains("claude"));
        assert!(disabled.contains("codex"));
        assert!(!disabled.contains("opencode-go"));
    }

    #[test]
    fn all_disables_every_known_provider() {
        let disabled = parse_disabled("all");
        assert!(disabled.contains("claude"));
        assert!(disabled.contains("codex"));
        assert!(disabled.contains("opencode-go"));
    }
}
