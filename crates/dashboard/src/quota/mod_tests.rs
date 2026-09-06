use super::*;

// Serializes every test that touches `DASHBOARD_OPENQUOTA_DB`/`HOME` —
// process env is global, so two tests racing on the same var would flake.
static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[test]
fn default_db_path_prefers_the_env_override() {
    let _guard = ENV_LOCK.lock().unwrap();
    std::env::set_var("DASHBOARD_OPENQUOTA_DB", "/tmp/some-other.db");
    let path = default_db_path();
    std::env::remove_var("DASHBOARD_OPENQUOTA_DB");
    assert_eq!(path, Some(PathBuf::from("/tmp/some-other.db")));
}

#[test]
fn default_db_path_falls_back_to_the_openquota_macos_path() {
    let _guard = ENV_LOCK.lock().unwrap();
    std::env::remove_var("DASHBOARD_OPENQUOTA_DB");
    let home = std::env::var_os("HOME").expect("HOME must be set in this test environment");
    let path = default_db_path().expect("HOME is set, so a path is always produced");
    let mut expected = PathBuf::from(home);
    expected.push("Library/Application Support/io.github.deviffyy.openquota/openquota.db");
    assert_eq!(path, expected);
}

#[tokio::test]
async fn spawn_poller_publishes_none_when_the_file_is_missing() {
    let missing = PathBuf::from("/tmp/dashboard-quota-tests-definitely-missing.db");
    let mut rx = spawn_poller(missing, Duration::from_secs(30));
    // The first read happens before the task's first sleep; wait for the
    // channel to report a value was actually published rather than
    // asserting on the channel's pre-publish initial value.
    rx.changed().await.expect("poller task is alive");
    assert_eq!(*rx.borrow(), None);
}

#[tokio::test]
async fn spawn_poller_publishes_rows_from_a_real_db() {
    let dir = tempfile::tempdir().expect("tempdir");
    let db_path = dir.path().join("openquota.db");
    store::build_fixture_db(&db_path);

    let mut rx = spawn_poller(db_path, Duration::from_secs(30));
    rx.changed().await.expect("poller task is alive");
    let rows = rx.borrow().clone().expect("fixture db has valid rows");
    assert!(!rows.is_empty());
}
