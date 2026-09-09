use super::*;
use std::sync::Mutex;

// Env-var mutation races across parallel tests in this process — same
// pattern as `claude::hook_tests::ENV_LOCK`.
static ENV_LOCK: Mutex<()> = Mutex::new(());

#[test]
fn debug_variant_name_strips_struct_fields() {
    #[derive(Debug)]
    #[allow(dead_code)]
    enum Sample {
        Plain,
        Struct { secret: &'static str },
        Tuple(&'static str),
    }

    assert_eq!(debug_variant_name(&Sample::Plain), "Plain");
    let rendered = debug_variant_name(&Sample::Struct {
        secret: "do-not-leak-me",
    });
    assert_eq!(rendered, "Struct");
    assert!(!rendered.contains("do-not-leak-me"));
    let rendered = debug_variant_name(&Sample::Tuple("do-not-leak-me-either"));
    assert_eq!(rendered, "Tuple");
    assert!(!rendered.contains("do-not-leak-me-either"));
}

#[test]
fn resolve_log_dir_prefers_env_override() {
    let _guard = ENV_LOCK.lock().unwrap();
    let prev = std::env::var_os(LOG_DIR_ENV_VAR);
    std::env::set_var(LOG_DIR_ENV_VAR, "/tmp/agentgrid-log-test-override");
    let dir = resolve_log_dir();
    match prev {
        Some(value) => std::env::set_var(LOG_DIR_ENV_VAR, value),
        None => std::env::remove_var(LOG_DIR_ENV_VAR),
    }
    assert_eq!(dir, PathBuf::from("/tmp/agentgrid-log-test-override"));
}

#[test]
fn resolve_log_dir_falls_back_to_home_when_unset() {
    let _guard = ENV_LOCK.lock().unwrap();
    let prev_dir = std::env::var_os(LOG_DIR_ENV_VAR);
    let prev_home = std::env::var_os("HOME");
    std::env::remove_var(LOG_DIR_ENV_VAR);
    std::env::set_var("HOME", "/home/testuser");
    let dir = resolve_log_dir();
    match prev_dir {
        Some(value) => std::env::set_var(LOG_DIR_ENV_VAR, value),
        None => std::env::remove_var(LOG_DIR_ENV_VAR),
    }
    match prev_home {
        Some(value) => std::env::set_var("HOME", value),
        None => std::env::remove_var("HOME"),
    }
    assert_eq!(dir, PathBuf::from("/home/testuser/.local/state/agentgrid"));
}

#[test]
fn next_event_id_is_monotonic_and_never_zero() {
    let first = next_event_id();
    let second = next_event_id();
    assert!(first >= 1);
    assert!(second > first);
}
