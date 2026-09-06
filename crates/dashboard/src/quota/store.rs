//! SQLite read and JSON parse for the `provider_snapshots` table OpenQuota
//! writes. No writes ever happen here — the connection is opened with
//! `SQLITE_OPEN_READ_ONLY`, so a bug in this module can corrupt this
//! process's own view of the data at worst, never OpenQuota's cache.

use std::collections::HashMap;
use std::path::Path;

use rusqlite::{Connection, OpenFlags};
use serde_json::Value;

use super::{ProviderQuota, QuotaWindow};

#[cfg(test)]
#[path = "store_tests.rs"]
mod tests;

#[derive(Debug)]
pub enum QuotaError {
    /// The DB file doesn't exist, isn't readable, or isn't a SQLite file.
    Open(rusqlite::Error),
    /// The file opened but the query itself failed — most likely the
    /// `provider_snapshots` table or its columns don't match what this
    /// module expects (a schema change upstream in OpenQuota).
    Query(rusqlite::Error),
}

impl std::fmt::Display for QuotaError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            QuotaError::Open(e) => write!(f, "opening OpenQuota cache: {e}"),
            QuotaError::Query(e) => write!(f, "reading provider_snapshots: {e}"),
        }
    }
}

impl std::error::Error for QuotaError {}

/// Reads every row of `provider_snapshots`, in `rowid` order, and parses
/// each `payload` into a [`ProviderQuota`]. A row whose `payload` isn't
/// valid JSON (or isn't a JSON object) is skipped — one provider's
/// malformed cache entry shouldn't hide every other provider's quotas.
/// Failing to open the file at all (missing, permissions, not a SQLite
/// file) is the one case this returns `Err` for, since at that point
/// there's nothing to report per-row.
pub fn read_all(db: &Path) -> Result<Vec<ProviderQuota>, QuotaError> {
    let conn = Connection::open_with_flags(
        db,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(QuotaError::Open)?;

    let labels = read_labels(&conn);

    let mut stmt = conn
        .prepare("SELECT provider_id, payload, refreshed_at FROM provider_snapshots ORDER BY rowid")
        .map_err(QuotaError::Query)?;

    let rows = stmt
        .query_map([], |row| {
            let provider_id: String = row.get(0)?;
            let payload: String = row.get(1)?;
            let refreshed_at: String = row.get(2)?;
            Ok((provider_id, payload, refreshed_at))
        })
        .map_err(QuotaError::Query)?;

    let mut out = Vec::new();
    for row in rows {
        let (provider_id, payload, refreshed_at) = row.map_err(QuotaError::Query)?;
        if let Some(mut quota) = parse_row(&provider_id, &payload, &refreshed_at) {
            quota.label = labels.get(&provider_id).cloned();
            out.push(quota);
        }
    }
    Ok(out)
}

/// Reads `provider_account_records`, keyed by `provider_id` (the same
/// values `provider_snapshots.provider_id` uses — `"codex"`,
/// `"codex@a53ea916"`), and returns each row's `label`. This table is
/// account-level metadata, separate from `provider_snapshots`'s own quota
/// payload, and — unlike that table — its absence isn't an error: an
/// older OpenQuota that predates account labels simply has no such table,
/// and a label is cosmetic, never load-bearing for the numbers this
/// module exists to read. So every failure mode here (no table, a query
/// error, a row whose payload isn't valid JSON, a payload with no
/// `label` or an empty one) collapses to "that `provider_id` has no
/// label" rather than propagating an error out of [`read_all`].
fn read_labels(conn: &Connection) -> HashMap<String, String> {
    let mut out = HashMap::new();
    let Ok(mut stmt) = conn.prepare("SELECT provider_id, payload FROM provider_account_records") else {
        return out;
    };
    let Ok(rows) = stmt.query_map([], |row| {
        let provider_id: String = row.get(0)?;
        let payload: String = row.get(1)?;
        Ok((provider_id, payload))
    }) else {
        return out;
    };
    for (provider_id, payload) in rows.flatten() {
        if let Some(label) = parse_label(&payload) {
            out.insert(provider_id, label);
        }
    }
    out
}

/// `None` when `payload` isn't valid JSON, has no `label` field, or that
/// field is present but empty/blank.
fn parse_label(payload: &str) -> Option<String> {
    let value: Value = serde_json::from_str(payload).ok()?;
    let label = value.get("label")?.as_str()?.trim();
    if label.is_empty() {
        None
    } else {
        Some(label.to_string())
    }
}

/// `None` when `payload` isn't valid JSON or isn't an object — the row is
/// dropped, not an error for the whole read.
fn parse_row(provider_id: &str, payload: &str, refreshed_at: &str) -> Option<ProviderQuota> {
    let value: Value = serde_json::from_str(payload).ok()?;
    let obj = value.as_object()?;

    let provider = provider_id
        .split_once('@')
        .map(|(before, _)| before)
        .unwrap_or(provider_id)
        .to_string();

    let plan = obj
        .get("plan")
        .and_then(Value::as_str)
        .map(str::to_string);

    let quotas = obj.get("quotas").and_then(Value::as_array);
    let session = quotas.and_then(|q| find_window(q, "session"));
    let weekly = quotas.and_then(|q| find_window(q, "weekly"));

    // A `refreshed_at` that fails to parse falls back to the epoch rather
    // than dropping the whole row — an unparseable timestamp shouldn't
    // hide a provider's quotas, and "very stale" is the safe direction to
    // fail in for a value the render side uses to decide staleness.
    let refreshed_at_ms = parse_rfc3339_millis(refreshed_at).unwrap_or(0);

    Some(ProviderQuota {
        provider_id: provider_id.to_string(),
        provider,
        plan,
        session,
        weekly,
        refreshed_at_ms,
        // Filled in by `read_all` from `provider_account_records`, keyed
        // by the same `provider_id` — this function only ever sees one
        // `provider_snapshots` row at a time, not that other table.
        label: None,
    })
}

fn find_window(quotas: &[Value], id: &str) -> Option<QuotaWindow> {
    let entry = quotas
        .iter()
        .find(|q| q.get("id").and_then(Value::as_str) == Some(id))?;
    let used_percent = entry.get("usedPercent").and_then(Value::as_f64)? as f32;
    let resets_at_ms = entry
        .get("resetsAt")
        .and_then(Value::as_str)
        .and_then(parse_rfc3339_millis);
    // `0` means "not periodic" (opencode's `monthly` entry) rather than a
    // real zero-length window, so it's folded into `None` here — the
    // render side never has to special-case `Some(0)`.
    let period_seconds = entry
        .get("periodSeconds")
        .and_then(Value::as_i64)
        .filter(|&p| p > 0);
    Some(QuotaWindow {
        used_percent,
        resets_at_ms,
        period_seconds,
    })
}

/// Hand-rolled RFC3339 parser for the two shapes OpenQuota writes:
/// fractional seconds with `Z` (`2026-09-05T21:49:59.840113Z`), whole
/// seconds with `Z` (`2026-09-06T01:51:45Z`), and fractional seconds with
/// a numeric offset (`2026-09-05T20:46:33.248865+00:00`). No dependency on
/// `chrono`/`time` — the workspace doesn't already carry one
/// (`cargo tree -p dashboard -e normal --depth 1` lists none), and this
/// grammar is narrow enough that a hand parser is less code than a new
/// dependency. Anything that doesn't fit the grammar returns `None`
/// rather than panicking — a timestamp is never load-bearing for
/// correctness here, only for a countdown string.
pub fn parse_rfc3339_millis(s: &str) -> Option<i64> {
    let bytes = s.as_bytes();
    if bytes.len() < 20 {
        return None;
    }
    let digits = |a: usize, b: usize| -> Option<i64> { s.get(a..b)?.parse::<i64>().ok() };

    if s.as_bytes().get(4) != Some(&b'-')
        || s.as_bytes().get(7) != Some(&b'-')
        || s.as_bytes().get(10) != Some(&b'T')
        || s.as_bytes().get(13) != Some(&b':')
        || s.as_bytes().get(16) != Some(&b':')
    {
        return None;
    }
    let year = digits(0, 4)?;
    let month = digits(5, 7)?;
    let day = digits(8, 10)?;
    let hour = digits(11, 13)?;
    let minute = digits(14, 16)?;
    let second = digits(17, 19)?;

    let mut rest = s.get(19..)?;
    let mut millis: i64 = 0;
    if let Some(frac) = rest.strip_prefix('.') {
        let frac_end = frac
            .find(['Z', '+', '-'])
            .unwrap_or(frac.len());
        let frac_digits = &frac[..frac_end];
        if frac_digits.is_empty() || !frac_digits.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        // Keep the first 3 digits (milliseconds); pad if fewer.
        let mut padded = frac_digits.to_string();
        while padded.len() < 3 {
            padded.push('0');
        }
        millis = padded[..3].parse().ok()?;
        rest = &frac[frac_end..];
    }

    let offset_seconds: i64 = if rest == "Z" {
        0
    } else if let Some(sign) = rest.chars().next() {
        if sign != '+' && sign != '-' {
            return None;
        }
        let body = &rest[1..];
        let (oh, om) = if let Some((h, m)) = body.split_once(':') {
            (h.parse::<i64>().ok()?, m.parse::<i64>().ok()?)
        } else if body.len() == 4 {
            (body[..2].parse::<i64>().ok()?, body[2..].parse::<i64>().ok()?)
        } else {
            return None;
        };
        let total = oh * 3600 + om * 60;
        if sign == '+' {
            -total
        } else {
            total
        }
    } else {
        return None;
    };

    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    if hour > 23 || minute > 59 || second > 60 {
        return None;
    }

    let days = days_from_civil(year, month, day);
    let secs_of_day = hour * 3600 + minute * 60 + second + offset_seconds;
    let epoch_secs = days * 86_400 + secs_of_day;
    Some(epoch_secs * 1000 + millis)
}

/// Builds a `provider_snapshots` table at `path` shaped like a real
/// OpenQuota cache: four valid rows modelled on the payloads actually seen
/// in `~/Library/Application Support/io.github.deviffyy.openquota/
/// openquota.db` (`claude`, `codex`, `codex@<hash>`, `opencode` — each
/// payload carries the same `usage`/`notices`/`valueMetrics` clutter the
/// real cache does, to prove the parser ignores it), one row whose
/// `payload` isn't valid JSON, and one row whose `resetsAt` isn't a
/// parseable timestamp. Shared between this module's own tests and
/// `quota::spawn_poller`'s tests, which is why it's `pub(crate)` rather
/// than nested inside `#[cfg(test)] mod tests`.
#[cfg(test)]
pub(crate) fn build_fixture_db(path: &Path) {
    let conn = Connection::open(path).expect("create fixture db");
    conn.execute(
        "CREATE TABLE provider_snapshots (
            provider_id TEXT PRIMARY KEY,
            payload TEXT NOT NULL,
            refreshed_at TEXT NOT NULL,
            identity_key TEXT
        )",
        [],
    )
    .expect("create table");

    let insert = |provider_id: &str, payload: &str, refreshed_at: &str| {
        conn.execute(
            "INSERT INTO provider_snapshots (provider_id, payload, refreshed_at, identity_key) \
             VALUES (?1, ?2, ?3, NULL)",
            rusqlite::params![provider_id, payload, refreshed_at],
        )
        .expect("insert fixture row");
    };

    insert(
        "claude",
        r#"{"providerId":"claude","plan":"Max 5x","quotas":[
            {"id":"session","label":"Session","usedPercent":63.0,"resetsAt":"2026-09-05T21:49:59.840113Z","periodSeconds":18000},
            {"id":"weekly","label":"Weekly","usedPercent":27.0,"resetsAt":"2026-09-07T07:59:59.707681Z","periodSeconds":604800},
            {"id":"fable","label":"Fable","usedPercent":8.0,"resetsAt":"2026-09-07T07:59:59.707924Z","periodSeconds":604800}
        ],"valueMetrics":[],"statusMetrics":[],"notices":["low balance"],"usage":{"today":{"tokens":130584807}},"warnings":[]}"#,
        "2026-09-05T21:49:59.840113Z",
    );
    insert(
        "codex",
        r#"{"providerId":"codex","plan":"Plus","quotas":[
            {"id":"session","label":"Session","usedPercent":0.0,"resetsAt":"2026-09-06T01:51:45Z","periodSeconds":18000},
            {"id":"weekly","label":"Weekly","usedPercent":17.0,"resetsAt":"2026-09-10T16:21:35Z","periodSeconds":604800}
        ],"valueMetrics":[{"id":"credits","label":"Extra Usage"}],"statusMetrics":[],"notices":[],"usage":{"today":null},"warnings":[]}"#,
        "2026-09-06T01:51:45Z",
    );
    insert(
        "opencode",
        r#"{"providerId":"opencode","plan":"Go","quotas":[
            {"id":"session","label":"Session","usedPercent":0.0,"resetsAt":"2026-09-06T01:51:45.455Z","periodSeconds":18000},
            {"id":"weekly","label":"Weekly","usedPercent":100.0,"resetsAt":"2026-09-07T00:00:00.455Z","periodSeconds":604800},
            {"id":"monthly","label":"Monthly","usedPercent":0.0,"resetsAt":"2026-10-03T03:27:50.455Z","periodSeconds":0}
        ],"valueMetrics":[],"statusMetrics":[],"notices":[],"usage":{"last30Days":{"tokens":620280687}},"warnings":[]}"#,
        "2026-09-05T20:46:33.248865+00:00",
    );
    insert(
        "codex@a53ea916",
        r#"{"providerId":"codex@a53ea916","plan":"Plus","quotas":[
            {"id":"session","label":"Session","usedPercent":0.0,"resetsAt":"2026-09-06T01:51:44Z","periodSeconds":18000},
            {"id":"weekly","label":"Weekly","usedPercent":58.0,"resetsAt":"2026-09-09T04:14:48Z","periodSeconds":604800}
        ],"valueMetrics":[{"id":"rateLimitResets","label":"Rate Limit Resets"}],"statusMetrics":[],"notices":[],"usage":{},"warnings":[]}"#,
        "2026-09-05T20:51:43.859991Z",
    );
    insert(
        "broken",
        r#"{"providerId":"broken","plan":"#, // truncated — invalid JSON, must be skipped
        "2026-09-05T20:51:43.859991Z",
    );
    insert(
        "oddtime",
        r#"{"providerId":"oddtime","plan":"Test","quotas":[
            {"id":"session","label":"Session","usedPercent":42.0,"resetsAt":"not-a-timestamp","periodSeconds":0}
        ],"valueMetrics":[],"statusMetrics":[],"notices":[],"usage":{},"warnings":[]}"#,
        "2026-09-05T20:51:43.859991Z",
    );

    // Account-level labels — a separate table from `provider_snapshots`,
    // keyed the same way by `provider_id`. `codex` gets a real label;
    // `codex@a53ea916` gets an empty payload (the shape OpenQuota writes
    // before its own label-writing change ships, per the task brief) so
    // `read_labels` has a "present row, no usable label" case to parse
    // alongside "no row at all" (`claude`/`opencode`, neither inserted
    // here).
    conn.execute(
        "CREATE TABLE provider_account_records (
            provider_family TEXT,
            identity_key TEXT,
            provider_id TEXT PRIMARY KEY,
            payload TEXT NOT NULL
        )",
        [],
    )
    .expect("create account records table");
    let insert_label = |provider_id: &str, payload: &str| {
        conn.execute(
            "INSERT INTO provider_account_records (provider_family, identity_key, provider_id, payload) \
             VALUES (NULL, NULL, ?1, ?2)",
            rusqlite::params![provider_id, payload],
        )
        .expect("insert account record fixture row");
    };
    insert_label("codex", r#"{"label":"Biz Tier"}"#);
    insert_label("codex@a53ea916", "{}");
}

/// Howard Hinnant's `days_from_civil`: days since the Unix epoch
/// (1970-01-01) for a proleptic-Gregorian civil date, valid for any year
/// including negative ones. `month`/`day` are the 1-based calendar values
/// (`month` in `1..=12`), already range-checked by the caller.
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400; // [0, 399]
    let mp = (month + 9) % 12; // [0, 11], Mar=0 .. Feb=11
    let doy = (153 * mp + 2) / 5 + day - 1; // [0, 365]
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy; // [0, 146096]
    era * 146_097 + doe - 719_468
}
