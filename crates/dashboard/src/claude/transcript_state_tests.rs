use super::*;
use crate::claude::transcript_decode::MULTI_BLOCK_MESSAGE_FIXTURE;
use std::io::Write;

fn write_all(path: &std::path::Path, contents: &str) {
    let mut file = std::fs::File::create(path).unwrap();
    file.write_all(contents.as_bytes()).unwrap();
}

fn key(id: u64) -> SessionKey {
    SessionKey::new(id)
}

#[test]
fn usage_is_none_until_the_first_assistant_line_is_read() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("t.jsonl");
    write_all(&path, "");
    let mut state = ClaudeTranscriptState::default();
    let top = key(1);
    state.register(top, path);
    state.refresh(top);

    assert_eq!(state.usage_for(top), None, "no assistant line seen yet");
    assert_eq!(state.model(top), None);
    assert_eq!(state.title(top), None);
}

/// Design rule 3, measured: a message split across several content-block
/// lines (each stamped with the whole call's usage) must contribute once,
/// not once per line. Naive per-line summing inflated real transcripts
/// 1.65x-2.67x; this fixture reproduces the exact duplication that caused
/// it.
#[test]
fn per_message_id_fold_is_not_inflated_by_multi_line_duplication() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("t.jsonl");
    write_all(&path, &(MULTI_BLOCK_MESSAGE_FIXTURE.join("\n") + "\n"));
    let mut state = ClaudeTranscriptState::default();
    let top = key(1);
    state.register(top, path);
    state.refresh(top);

    // The fixture's three lines each carry input:100/output:50 stamped on
    // the *same* message_id. A naive per-line sum would report 300/150.
    let usage = state.usage_for(top).expect("usage established");
    assert_eq!(usage.input_tokens, 100);
    assert_eq!(usage.output_tokens, 50);
}

#[test]
fn distinct_message_ids_do_sum() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("t.jsonl");
    write_all(
        &path,
        "{\"type\":\"assistant\",\"message\":{\"id\":\"m1\",\"model\":\"x\",\"usage\":{\"input_tokens\":10,\"output_tokens\":1}}}\n\
         {\"type\":\"assistant\",\"message\":{\"id\":\"m2\",\"model\":\"x\",\"usage\":{\"input_tokens\":20,\"output_tokens\":2}}}\n",
    );
    let mut state = ClaudeTranscriptState::default();
    let top = key(1);
    state.register(top, path);
    state.refresh(top);

    let usage = state.usage_for(top).unwrap();
    assert_eq!(usage.input_tokens, 30);
    assert_eq!(usage.output_tokens, 3);
}

#[test]
fn last_ai_title_line_wins() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("t.jsonl");
    write_all(
        &path,
        "{\"type\":\"ai-title\",\"aiTitle\":\"first draft\"}\n\
         {\"type\":\"ai-title\",\"aiTitle\":\"final title\"}\n",
    );
    let mut state = ClaudeTranscriptState::default();
    let top = key(1);
    state.register(top, path);
    state.refresh(top);

    assert_eq!(state.title(top), Some("final title"));
}

#[test]
fn a_transcript_rewrite_recovers_correct_totals_through_the_full_stack() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("t.jsonl");
    write_all(
        &path,
        "{\"type\":\"assistant\",\"message\":{\"id\":\"m1\",\"model\":\"x\",\"usage\":{\"input_tokens\":1000,\"output_tokens\":1000}}}\n",
    );
    let mut state = ClaudeTranscriptState::default();
    let top = key(1);
    state.register(top, path.clone());
    state.refresh(top);
    assert_eq!(state.usage_for(top).unwrap().input_tokens, 1000);

    // Replace with a shorter, unrelated file -- a genuine rewrite, not
    // growth. Recovery must reflect only the new content, never a stale
    // total left over from before the rewrite.
    let replacement = dir.path().join("t.jsonl.new");
    write_all(
        &replacement,
        "{\"type\":\"assistant\",\"message\":{\"id\":\"m2\",\"model\":\"x\",\"usage\":{\"input_tokens\":5,\"output_tokens\":5}}}\n",
    );
    std::fs::rename(&replacement, &path).unwrap();
    state.refresh(top);

    let usage = state.usage_for(top).unwrap();
    assert_eq!(
        usage.input_tokens, 5,
        "must not retain the pre-rewrite total"
    );
    assert_eq!(usage.output_tokens, 5);
}

/// Design rule 5: a parent's usage is its own fold plus every child's
/// last-known usage, retained past that child's tombstone -- exercised here
/// with one live and one dead child, plus a parent that has no transcript of
/// its own at all (the field-drop case, R14).
#[test]
fn parent_rollup_includes_live_and_tombstoned_children() {
    let dir = tempfile::tempdir().unwrap();
    let child_a_path = dir.path().join("child-a.jsonl");
    let child_b_path = dir.path().join("child-b.jsonl");
    write_all(
        &child_a_path,
        "{\"type\":\"assistant\",\"message\":{\"id\":\"a1\",\"model\":\"x\",\"usage\":{\"input_tokens\":10,\"output_tokens\":1}}}\n",
    );
    write_all(
        &child_b_path,
        "{\"type\":\"assistant\",\"message\":{\"id\":\"b1\",\"model\":\"x\",\"usage\":{\"input_tokens\":20,\"output_tokens\":2}}}\n",
    );

    let mut state = ClaudeTranscriptState::default();
    let parent = key(1);
    let child_a = key(2);
    let child_b = key(3);
    // Parent itself never gets a transcript_path (e.g. R14's field-drop) --
    // rollup must still work from children alone.
    state.register(child_a, child_a_path);
    state.register(child_b, child_b_path);
    state.refresh(child_a);
    state.refresh(child_b);
    state.note_child_usage(parent, child_a);
    state.note_child_usage(parent, child_b);

    let before_tombstone = state.usage_for(parent).unwrap();
    assert_eq!(before_tombstone.input_tokens, 30);

    // child_b finishes (SubagentStop): its live reader goes away, but its
    // last-known usage must still count toward the parent.
    state.forget_child_reader(child_b);
    assert_eq!(
        state.usage_for(child_b),
        None,
        "child_b's own tile has nothing left to show"
    );
    let after_tombstone = state.usage_for(parent).unwrap();
    assert_eq!(
        after_tombstone.input_tokens, 30,
        "a dead child's last-known usage must still be counted"
    );
}

#[test]
fn a_live_childs_own_usage_excludes_its_parent_and_siblings() {
    let dir = tempfile::tempdir().unwrap();
    let parent_path = dir.path().join("parent.jsonl");
    let child_path = dir.path().join("child.jsonl");
    write_all(
        &parent_path,
        "{\"type\":\"assistant\",\"message\":{\"id\":\"p1\",\"model\":\"x\",\"usage\":{\"input_tokens\":100,\"output_tokens\":0}}}\n",
    );
    write_all(
        &child_path,
        "{\"type\":\"assistant\",\"message\":{\"id\":\"c1\",\"model\":\"x\",\"usage\":{\"input_tokens\":7,\"output_tokens\":0}}}\n",
    );

    let mut state = ClaudeTranscriptState::default();
    let parent = key(1);
    let child = key(2);
    state.register(parent, parent_path);
    state.register(child, child_path);
    state.refresh(parent);
    state.refresh(child);
    state.note_child_usage(parent, child);

    assert_eq!(state.usage_for(child).unwrap().input_tokens, 7);
    assert_eq!(state.usage_for(parent).unwrap().input_tokens, 107);
}

#[test]
fn forget_session_drops_its_own_reader_and_its_childrens_rollup() {
    let dir = tempfile::tempdir().unwrap();
    let child_path = dir.path().join("child.jsonl");
    write_all(
        &child_path,
        "{\"type\":\"assistant\",\"message\":{\"id\":\"c1\",\"model\":\"x\",\"usage\":{\"input_tokens\":7,\"output_tokens\":0}}}\n",
    );
    let mut state = ClaudeTranscriptState::default();
    let parent = key(1);
    let child = key(2);
    state.register(child, child_path);
    state.refresh(child);
    state.note_child_usage(parent, child);
    assert!(state.usage_for(parent).is_some());

    state.forget_session(parent);
    assert_eq!(state.usage_for(parent), None);
}
