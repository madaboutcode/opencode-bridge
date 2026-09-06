//! Throwaway debug tool: list sessions straight from the opencode server,
//! filtered by a directory substring, with age-from-now for each. Not part
//! of the crate's real surface — delete after use.
use std::time::{SystemTime, UNIX_EPOCH};

fn main() {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("build runtime")
        .block_on(run());
}

async fn run() {
    let filter = std::env::args().nth(1).unwrap_or_default();
    let bin = opencode_client::resolve_bin();
    let creds = opencode_client::pair(&bin).await.expect("pair");
    let client = opencode_client::Client::new(bin, creds);
    let sessions = client.list_sessions().await.expect("list_sessions");
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64;

    let mut matched = 0;
    for s in &sessions {
        let dir = s
            .location
            .as_ref()
            .map(|l| l.directory.clone())
            .unwrap_or_default();
        if !filter.is_empty() && !dir.contains(&filter) {
            continue;
        }
        matched += 1;
        let age_s = (now - s.time.updated) / 1000;
        // Same rule as dashboard's opencode/reconcile.rs::is_running.
        let running = s.outcome.is_none()
            || s.time
                .idle
                .map(|idle| idle < s.time.updated)
                .unwrap_or(true);
        println!(
            "id={} parent={:?} dir={} title={:?} updated={}s ago created={}s ago outcome={:?} idle={:?} running={}",
            s.id,
            s.parent_id,
            dir,
            s.title,
            age_s,
            (now - s.time.created) / 1000,
            s.outcome,
            s.time.idle,
            running
        );
    }
    println!(
        "--- {matched} matched / {} total sessions ---",
        sessions.len()
    );
}
