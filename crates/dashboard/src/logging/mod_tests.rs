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

#[test]
fn log_dropped_frame_names_the_guard_and_kind() {
    use std::sync::Arc;

    #[derive(Clone, Default)]
    struct BufWriter(Arc<Mutex<Vec<u8>>>);
    impl std::io::Write for BufWriter {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for BufWriter {
        type Writer = BufWriter;
        fn make_writer(&'a self) -> Self::Writer {
            self.clone()
        }
    }

    let buf = BufWriter::default();
    let subscriber = tracing_subscriber::fmt()
        .with_writer(buf.clone())
        .with_ansi(false)
        .finish();
    tracing::subscriber::with_default(subscriber, || {
        log_dropped_frame("missing_seq", "permission.asked");
    });
    let output = String::from_utf8(buf.0.lock().unwrap().clone()).unwrap();
    assert!(output.contains("frame_dropped"), "got: {output}");
    assert!(output.contains("guard=\"missing_seq\""), "got: {output}");
    assert!(
        output.contains("kind=\"permission.asked\""),
        "got: {output}"
    );
}

#[test]
fn log_transition_names_the_session_key_event_kind_and_publication() {
    use std::sync::Arc;

    #[derive(Clone, Default)]
    struct BufWriter(Arc<Mutex<Vec<u8>>>);
    impl std::io::Write for BufWriter {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for BufWriter {
        type Writer = BufWriter;
        fn make_writer(&'a self) -> Self::Writer {
            self.clone()
        }
    }

    #[derive(Debug)]
    #[allow(dead_code)]
    struct FakeSessionKey(u64);
    #[derive(Debug)]
    #[allow(dead_code)]
    enum FakeEventKind {
        TurnStarted,
    }
    #[derive(Debug)]
    #[allow(dead_code)]
    enum FakePublication {
        Snapshot(&'static str),
    }

    let buf = BufWriter::default();
    let subscriber = tracing_subscriber::fmt()
        .with_writer(buf.clone())
        .with_ansi(false)
        .finish();
    tracing::subscriber::with_default(subscriber, || {
        log_transition(
            &FakeSessionKey(7),
            &FakeEventKind::TurnStarted,
            &FakePublication::Snapshot("irrelevant inner content"),
        );
    });
    let output = String::from_utf8(buf.0.lock().unwrap().clone()).unwrap();
    assert!(output.contains("state_transition"), "got: {output}");
    // Same-session correlation across log lines is the whole point of this
    // record (`DESIGN.md`'s Correlation section) -- the key must appear.
    assert!(
        output.contains("session_key=FakeSessionKey(7)"),
        "got: {output}"
    );
    assert!(
        output.contains("event_kind=\"TurnStarted\""),
        "got: {output}"
    );
    assert!(output.contains("publication=\"Snapshot\""), "got: {output}");
    // Publication's inner content is a projection, which may carry session
    // content -- must never reach the log, same rule debug_variant_name
    // already enforces for event_kind.
    assert!(
        !output.contains("irrelevant inner content"),
        "got: {output}"
    );
}
