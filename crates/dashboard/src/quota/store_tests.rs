use super::*;

#[test]
fn missing_file_is_an_error() {
    let path = Path::new("/tmp/dashboard-quota-tests-definitely-missing.db");
    let result = read_all(path);
    assert!(matches!(result, Err(QuotaError::Open(_))));
}

#[test]
fn reads_all_valid_rows_in_insertion_order_and_skips_the_broken_ones() {
    let dir = tempfile::tempdir().expect("tempdir");
    let db_path = dir.path().join("openquota.db");
    build_fixture_db(&db_path);

    let rows = read_all(&db_path).expect("fixture db reads cleanly");

    // 6 rows inserted; "broken" (invalid JSON) is dropped, everything else
    // (including "oddtime", whose `resetsAt` doesn't parse) is kept.
    let ids: Vec<&str> = rows.iter().map(|r| r.provider_id.as_str()).collect();
    assert_eq!(
        ids,
        vec!["claude", "codex", "opencode", "codex@a53ea916", "oddtime"]
    );
}

#[test]
fn provider_is_derived_from_provider_id_before_the_at_sign() {
    let dir = tempfile::tempdir().expect("tempdir");
    let db_path = dir.path().join("openquota.db");
    build_fixture_db(&db_path);

    let rows = read_all(&db_path).expect("fixture db reads cleanly");
    let second_codex = rows
        .iter()
        .find(|r| r.provider_id == "codex@a53ea916")
        .expect("second codex row present");
    assert_eq!(second_codex.provider, "codex");

    let first_codex = rows
        .iter()
        .find(|r| r.provider_id == "codex")
        .expect("first codex row present");
    assert_eq!(first_codex.provider, "codex");
}

#[test]
fn session_and_weekly_windows_map_percent_and_reset_correctly() {
    let dir = tempfile::tempdir().expect("tempdir");
    let db_path = dir.path().join("openquota.db");
    build_fixture_db(&db_path);

    let rows = read_all(&db_path).expect("fixture db reads cleanly");
    let claude = rows
        .iter()
        .find(|r| r.provider_id == "claude")
        .expect("claude row present");

    assert_eq!(claude.plan.as_deref(), Some("Max 5x"));
    let session = claude
        .session
        .as_ref()
        .expect("claude has a session window");
    assert_eq!(session.used_percent, 63.0);
    assert_eq!(
        session.resets_at_ms,
        Some(parse_rfc3339_millis("2026-09-05T21:49:59.840113Z").unwrap())
    );
    assert_eq!(session.period_seconds, Some(18_000));

    let weekly = claude.weekly.as_ref().expect("claude has a weekly window");
    assert_eq!(weekly.used_percent, 27.0);
    assert_eq!(weekly.period_seconds, Some(604_800));
}

#[test]
fn a_zero_period_seconds_is_treated_as_absent() {
    let dir = tempfile::tempdir().expect("tempdir");
    let db_path = dir.path().join("openquota.db");
    build_fixture_db(&db_path);

    let rows = read_all(&db_path).expect("fixture db reads cleanly");
    let odd = rows
        .iter()
        .find(|r| r.provider_id == "oddtime")
        .expect("oddtime row present");
    let session = odd
        .session
        .as_ref()
        .expect("oddtime still has a session window");
    // `oddtime`'s fixture payload sets `periodSeconds` to 0 — a real
    // OpenQuota window is never zero-length, so 0 is folded into `None`
    // the same way a missing field would be.
    assert_eq!(session.period_seconds, None);
}

#[test]
fn a_window_with_an_unparseable_reset_is_kept_with_no_reset_time() {
    let dir = tempfile::tempdir().expect("tempdir");
    let db_path = dir.path().join("openquota.db");
    build_fixture_db(&db_path);

    let rows = read_all(&db_path).expect("fixture db reads cleanly");
    let odd = rows
        .iter()
        .find(|r| r.provider_id == "oddtime")
        .expect("oddtime row present");
    let session = odd
        .session
        .as_ref()
        .expect("oddtime still has a session window");
    assert_eq!(session.used_percent, 42.0);
    assert_eq!(session.resets_at_ms, None);
}

// ---------------------------------------------------------------------
// provider_account_records / labels
// ---------------------------------------------------------------------

#[test]
fn a_label_present_in_account_records_is_attached_by_provider_id() {
    let dir = tempfile::tempdir().expect("tempdir");
    let db_path = dir.path().join("openquota.db");
    build_fixture_db(&db_path);

    let rows = read_all(&db_path).expect("fixture db reads cleanly");
    let codex = rows
        .iter()
        .find(|r| r.provider_id == "codex")
        .expect("codex row present");
    assert_eq!(codex.label.as_deref(), Some("Biz Tier"));
}

#[test]
fn an_empty_account_record_payload_has_no_label() {
    let dir = tempfile::tempdir().expect("tempdir");
    let db_path = dir.path().join("openquota.db");
    build_fixture_db(&db_path);

    let rows = read_all(&db_path).expect("fixture db reads cleanly");
    // `codex@a53ea916`'s account record payload is `{}` — the shape
    // OpenQuota writes before it starts populating `label`.
    let second_codex = rows
        .iter()
        .find(|r| r.provider_id == "codex@a53ea916")
        .expect("second codex row present");
    assert_eq!(second_codex.label, None);
}

#[test]
fn a_provider_with_no_account_record_row_has_no_label() {
    let dir = tempfile::tempdir().expect("tempdir");
    let db_path = dir.path().join("openquota.db");
    build_fixture_db(&db_path);

    let rows = read_all(&db_path).expect("fixture db reads cleanly");
    let claude = rows
        .iter()
        .find(|r| r.provider_id == "claude")
        .expect("claude row present");
    assert_eq!(claude.label, None);
}

#[test]
fn a_missing_account_records_table_yields_no_labels_and_no_error() {
    let dir = tempfile::tempdir().expect("tempdir");
    let db_path = dir.path().join("openquota.db");
    // A minimal db with only `provider_snapshots` — no
    // `provider_account_records` table at all, the shape an older
    // OpenQuota (predating account labels) would leave on disk.
    let conn = Connection::open(&db_path).expect("create db");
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
    conn.execute(
        "INSERT INTO provider_snapshots (provider_id, payload, refreshed_at, identity_key) \
         VALUES (?1, ?2, ?3, NULL)",
        rusqlite::params![
            "codex",
            r#"{"providerId":"codex","plan":"Plus","quotas":[],"valueMetrics":[],"statusMetrics":[],"notices":[],"usage":{},"warnings":[]}"#,
            "2026-09-06T01:51:45Z",
        ],
    )
    .expect("insert row");
    drop(conn); // close the write handle before read_all reopens read-only.

    let rows = read_all(&db_path).expect("reads cleanly without the account-records table");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].label, None);
}

#[test]
fn parse_rfc3339_millis_handles_the_three_shapes_openquota_writes() {
    assert_eq!(
        parse_rfc3339_millis("2026-09-05T21:49:59.840113Z"),
        parse_rfc3339_millis("2026-09-05T21:49:59Z").map(|ms| ms + 840)
    );
    assert_eq!(
        parse_rfc3339_millis("2026-09-06T01:51:45Z"),
        Some(1_788_659_505_000)
    );
    assert_eq!(
        parse_rfc3339_millis("2026-09-05T20:46:33.248865+00:00"),
        parse_rfc3339_millis("2026-09-05T20:46:33Z").map(|ms| ms + 248)
    );
}

#[test]
fn parse_rfc3339_millis_rejects_garbage() {
    assert_eq!(parse_rfc3339_millis("not-a-timestamp"), None);
    assert_eq!(parse_rfc3339_millis(""), None);
    assert_eq!(parse_rfc3339_millis("2026-09-06"), None);
}
