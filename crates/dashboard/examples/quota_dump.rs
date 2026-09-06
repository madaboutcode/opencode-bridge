//! Evidence harness for `dashboard::quota` — proves `read_all` finds and
//! parses the real OpenQuota cache on this machine, not just a fixture.
//!
//! Run with: `cargo run -p dashboard --example quota_dump`

use dashboard::quota::{default_db_path, read_all};

fn pct(window: &Option<dashboard::quota::QuotaWindow>) -> String {
    match window {
        Some(w) => format!("{:.0}%", w.used_percent),
        None => "-".to_string(),
    }
}

fn resets(window: &Option<dashboard::quota::QuotaWindow>) -> String {
    match window.as_ref().and_then(|w| w.resets_at_ms) {
        Some(ms) => ms.to_string(),
        None => "-".to_string(),
    }
}

fn main() {
    let Some(db) = default_db_path() else {
        eprintln!("quota_dump: no DB path (HOME unset, no DASHBOARD_OPENQUOTA_DB override)");
        std::process::exit(1);
    };
    println!("db: {}", db.display());

    match read_all(&db) {
        Ok(rows) => {
            for row in &rows {
                println!(
                    "{:<16} plan={:<10} session%={:<5} session_resets={:<15} weekly%={:<5} weekly_resets={}",
                    row.provider_id,
                    row.plan.as_deref().unwrap_or("-"),
                    pct(&row.session),
                    resets(&row.session),
                    pct(&row.weekly),
                    resets(&row.weekly),
                );
            }
            if rows.is_empty() {
                println!("(no rows)");
            }
        }
        Err(e) => {
            eprintln!("quota_dump: read_all failed: {e}");
            std::process::exit(1);
        }
    }
}
