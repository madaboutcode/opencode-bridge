//! Acceptance criterion 4 (`tasks/2026-09-16-session-metadata/design.md`):
//! rewriting a transcript underneath a running tailer — truncate, replace
//! with a shorter file, or swap the inode entirely — recovers correctly
//! rather than producing garbage or a stuck read. Every test here uses a
//! real temp file and real filesystem operations, never a mock: the
//! behaviour under test belongs to the file, not to a substitute for one.

use super::*;
use std::io::Write;

fn write_all(path: &std::path::Path, contents: &str) {
    let mut file = File::create(path).unwrap();
    file.write_all(contents.as_bytes()).unwrap();
}

fn append(path: &std::path::Path, contents: &str) {
    use std::fs::OpenOptions;
    let mut file = OpenOptions::new().append(true).open(path).unwrap();
    file.write_all(contents.as_bytes()).unwrap();
}

#[test]
fn poll_on_a_missing_file_is_an_io_error() {
    let dir = tempfile::tempdir().unwrap();
    let mut tailer = TranscriptTailer::new(dir.path().join("never-created.jsonl"));
    assert!(tailer.poll().is_err());
}

#[test]
fn poll_returns_nothing_new_when_the_file_has_not_grown() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("t.jsonl");
    write_all(&path, "line-1\n");
    let mut tailer = TranscriptTailer::new(path);

    let first = tailer.poll().unwrap();
    assert_eq!(first.lines, vec!["line-1".to_owned()]);
    assert!(!first.rewritten);

    let second = tailer.poll().unwrap();
    assert!(second.lines.is_empty());
    assert!(!second.rewritten);
}

#[test]
fn poll_returns_only_the_bytes_appended_since_the_last_poll() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("t.jsonl");
    write_all(&path, "line-1\n");
    let mut tailer = TranscriptTailer::new(path.clone());
    assert_eq!(tailer.poll().unwrap().lines, vec!["line-1".to_owned()]);

    append(&path, "line-2\nline-3\n");
    let second = tailer.poll().unwrap();
    assert!(!second.rewritten);
    assert_eq!(second.lines, vec!["line-2".to_owned(), "line-3".to_owned()]);
}

#[test]
fn an_incomplete_trailing_line_is_buffered_until_its_newline_arrives() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("t.jsonl");
    write_all(&path, "line-1\npartial");
    let mut tailer = TranscriptTailer::new(path.clone());
    assert_eq!(tailer.poll().unwrap().lines, vec!["line-1".to_owned()]);

    append(&path, "-line-2\n");
    let second = tailer.poll().unwrap();
    assert_eq!(second.lines, vec!["partial-line-2".to_owned()]);
}

#[test]
fn truncate_then_rewrite_is_detected_and_recovers_full_content() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("t.jsonl");
    write_all(&path, "line-1\nline-2\n");
    let mut tailer = TranscriptTailer::new(path.clone());
    assert_eq!(
        tailer.poll().unwrap().lines,
        vec!["line-1".to_owned(), "line-2".to_owned()]
    );

    // Truncate in place to something shorter than what was already read,
    // then write genuinely different content — same inode, smaller length.
    write_all(&path, "replaced-1\n");
    let poll = tailer.poll().unwrap();
    assert!(
        poll.rewritten,
        "a size regression on the same file must be detected"
    );
    assert_eq!(poll.lines, vec!["replaced-1".to_owned()]);
}

#[test]
fn replace_with_a_shorter_file_is_detected_and_recovers_full_content() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("t.jsonl");
    write_all(&path, "line-1\nline-2\nline-3\n");
    let mut tailer = TranscriptTailer::new(path.clone());
    assert_eq!(tailer.poll().unwrap().lines.len(), 3);

    // Atomic replace (rename over the same path): a fresh inode, and this
    // one happens to be shorter than the bytes already consumed.
    let replacement = dir.path().join("t.jsonl.new");
    write_all(&replacement, "short\n");
    std::fs::rename(&replacement, &path).unwrap();

    let poll = tailer.poll().unwrap();
    assert!(
        poll.rewritten,
        "a replaced file must be detected as a rewrite"
    );
    assert_eq!(poll.lines, vec!["short".to_owned()]);
}

#[test]
fn inode_swap_to_a_longer_file_is_still_detected_as_a_rewrite() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("t.jsonl");
    write_all(&path, "line-1\n");
    let mut tailer = TranscriptTailer::new(path.clone());
    assert_eq!(tailer.poll().unwrap().lines, vec!["line-1".to_owned()]);

    // A same-or-longer replacement is still a distinct inode, and must not
    // be treated as ordinary growth of the original file (which would
    // splice unrelated content together at the old offset).
    let replacement = dir.path().join("t.jsonl.new");
    write_all(&replacement, "brand-new-1\nbrand-new-2\n");
    std::fs::rename(&replacement, &path).unwrap();

    let poll = tailer.poll().unwrap();
    assert!(
        poll.rewritten,
        "an inode change must be detected even when length grew"
    );
    assert_eq!(
        poll.lines,
        vec!["brand-new-1".to_owned(), "brand-new-2".to_owned()]
    );
}

#[test]
fn repeated_rewrite_to_identical_content_is_idempotent() {
    // Design rule 3's "idempotent by construction" claim, exercised at the
    // byte layer: resyncing to the exact same bytes twice in a row yields
    // the exact same lines twice in a row.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("t.jsonl");
    write_all(&path, "line-1\nline-2\n");
    let mut tailer = TranscriptTailer::new(path.clone());
    let first = tailer.poll().unwrap();

    let replacement = dir.path().join("t.jsonl.new");
    write_all(&replacement, "line-1\nline-2\n");
    std::fs::rename(&replacement, &path).unwrap();
    let second = tailer.poll().unwrap();

    assert!(second.rewritten);
    assert_eq!(first.lines, second.lines);
}
