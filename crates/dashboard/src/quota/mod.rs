//! Native quota integration: construct the registered providers, perform the
//! one startup discovery pass, and hand the discovered accounts to the
//! provider-neutral scheduler. The scheduler owns asynchronous usage polling
//! and publishes render-ready snapshots on a `watch` channel.

pub mod model;
pub mod provider;
pub mod providers;
pub mod scheduler;

use std::sync::Arc;

use chrono::Utc;
use tokio::sync::watch;

/// Constructs the in-scope native providers, discovers their accounts once at
/// startup, and starts T05's scheduler with the resulting states.
pub async fn spawn_native_poller() -> watch::Receiver<Vec<model::AccountQuota>> {
    use provider::Provider;
    use providers::claude::ClaudeProvider;
    use providers::codex::CodexProvider;
    use providers::opencode::OpenCodeGoProvider;
    use scheduler::Scheduler;

    let providers: Vec<Arc<dyn Provider + Send + Sync>> = vec![
        Arc::new(ClaudeProvider::default()),
        Arc::new(CodexProvider::default()),
        Arc::new(OpenCodeGoProvider::default()),
    ];
    let scheduler = Scheduler::new(providers);
    let states = scheduler.discover_all(Utc::now()).await;
    scheduler.spawn(states)
}
