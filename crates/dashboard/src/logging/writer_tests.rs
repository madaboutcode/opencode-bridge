use super::*;
use std::io::Read as _;

fn read_to_string(path: &Path) -> String {
    let mut buf = String::new();
    if let Ok(mut file) = File::open(path) {
        let _ = file.read_to_string(&mut buf);
    }
    buf
}

#[test]
fn writes_land_in_the_base_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("agentgrid.log");
    let mut writer = RotatingWriter::new(path.clone(), 10_000, 3);
    writer.write_all(b"line one").unwrap();
    writer.write_all(b"line two").unwrap();
    let content = read_to_string(&path);
    assert!(content.contains("line one"));
    assert!(content.contains("line two"));
    assert!(!writer.is_disabled());
}

#[test]
fn exceeding_the_cap_rolls_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("agentgrid.log");
    // Each line is ~10 bytes with the appended newline; cap at 25 bytes so
    // the third line cannot fit without a roll.
    let mut writer = RotatingWriter::new(path.clone(), 25, 3);
    writer.write_all(b"AAAAAAAAA").unwrap(); // 10 bytes w/ newline
    writer.write_all(b"BBBBBBBBB").unwrap(); // 20 bytes total so far
    assert!(!dir.path().join("agentgrid.log.1").exists());

    writer.write_all(b"CCCCCCCCC").unwrap(); // would exceed 25 -> rolls
    assert!(dir.path().join("agentgrid.log.1").exists());
    let rolled = read_to_string(&dir.path().join("agentgrid.log.1"));
    assert!(rolled.contains("AAAAAAAAA"));
    assert!(rolled.contains("BBBBBBBBB"));
    let base = read_to_string(&path);
    assert!(base.contains("CCCCCCCCC"));
    assert!(!base.contains("AAAAAAAAA"));
}

#[test]
fn rotation_drops_the_oldest_file_past_the_cap() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("agentgrid.log");
    // base + .1 + .2. 3 files total means content survives 2 rotations
    // before anything is actually dropped; a 3rd rotation ("seven") is
    // needed to push "one" out of every retained generation.
    let mut writer = RotatingWriter::new(path.clone(), 12, 3);
    for line in ["one", "two", "three", "four", "five", "six", "seven"] {
        writer.write_all(line.as_bytes()).unwrap();
    }
    // Only 3 files total should ever exist: base, .1, .2 — never .3.
    assert!(!dir.path().join("agentgrid.log.3").exists());
    assert!(dir.path().join("agentgrid.log.2").exists());
    // The oldest lines ("one") must have fallen off the end entirely, while
    // the newest ("seven") is present.
    let all = read_to_string(&path)
        + &read_to_string(&dir.path().join("agentgrid.log.1"))
        + &read_to_string(&dir.path().join("agentgrid.log.2"));
    assert!(!all.contains("one\n"));
    assert!(all.contains("seven"));
}

#[test]
fn a_failed_open_disables_the_writer_without_panicking() {
    // Point the "file" path at a directory: opening it for append fails
    // (simulating the underlying "any I/O error" case — full disk,
    // permission denied, path unavailable all fail the same way here).
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("is-a-directory");
    fs::create_dir(&path).unwrap();

    let mut writer = RotatingWriter::new(path, 10_000, 3);
    assert!(writer.is_disabled());

    // Further writes must not panic, must not error out to the caller, and
    // must not retry — is_disabled() stays true afterward.
    let result = writer.write_all(b"this should be silently dropped");
    assert!(result.is_ok());
    assert!(writer.is_disabled());
}

#[test]
fn make_writer_shares_state_with_the_original() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("agentgrid.log");
    let writer = RotatingWriter::new(path.clone(), 10_000, 3);
    let mut handle = writer.make_writer();
    handle.write_all(b"via make_writer").unwrap();
    assert!(read_to_string(&path).contains("via make_writer"));
}
