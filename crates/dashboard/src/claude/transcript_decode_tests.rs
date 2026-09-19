use super::*;

fn usage(input: u64, output: u64, cache_read: u64, cache_creation: u64) -> Usage {
    Usage {
        input_tokens: input,
        output_tokens: output,
        cache_read_tokens: cache_read,
        cache_creation_tokens: cache_creation,
        reasoning_tokens: 0,
    }
}

#[test]
fn assistant_line_decodes_id_model_and_usage() {
    let line = r#"{"type":"assistant","message":{"id":"msg_1","model":"claude-sonnet-5","usage":{"input_tokens":10,"output_tokens":20,"cache_read_input_tokens":5,"cache_creation_input_tokens":1}}}"#;
    assert_eq!(
        decode_line(line),
        Some(TranscriptFact::Assistant {
            message_id: "msg_1".to_owned(),
            model: Some("claude-sonnet-5".to_owned()),
            usage: usage(10, 20, 5, 1),
        })
    );
}

#[test]
fn assistant_line_with_missing_usage_fields_defaults_them_to_zero() {
    let line =
        r#"{"type":"assistant","message":{"id":"msg_1","model":"m","usage":{"input_tokens":10}}}"#;
    assert_eq!(
        decode_line(line),
        Some(TranscriptFact::Assistant {
            message_id: "msg_1".to_owned(),
            model: Some("m".to_owned()),
            usage: usage(10, 0, 0, 0),
        })
    );
}

#[test]
fn assistant_line_without_a_model_decodes_model_as_none() {
    let line = r#"{"type":"assistant","message":{"id":"msg_1","usage":{"input_tokens":1}}}"#;
    assert_eq!(
        decode_line(line),
        Some(TranscriptFact::Assistant {
            message_id: "msg_1".to_owned(),
            model: None,
            usage: usage(1, 0, 0, 0),
        })
    );
}

#[test]
fn assistant_line_missing_message_id_decodes_to_none() {
    let line = r#"{"type":"assistant","message":{"usage":{"input_tokens":1}}}"#;
    assert_eq!(decode_line(line), None);
}

#[test]
fn assistant_line_missing_usage_decodes_to_none() {
    let line = r#"{"type":"assistant","message":{"id":"msg_1"}}"#;
    assert_eq!(decode_line(line), None);
}

#[test]
fn ai_title_line_decodes_the_title() {
    let line = r#"{"type":"ai-title","aiTitle":"Fix the flaky retry test"}"#;
    assert_eq!(
        decode_line(line),
        Some(TranscriptFact::AiTitle(
            "Fix the flaky retry test".to_owned()
        ))
    );
}

#[test]
fn ai_title_line_missing_the_title_field_decodes_to_none() {
    let line = r#"{"type":"ai-title"}"#;
    assert_eq!(decode_line(line), None);
}

#[test]
fn unrecognized_type_decodes_to_none() {
    // Real transcripts also carry `user`/`system`/`summary` lines and
    // others this module has no evidenced need to read — `claude.md` R14
    // permits only title/model/usage extraction, never message content.
    let line = r#"{"type":"user","message":{"content":"do the thing"}}"#;
    assert_eq!(decode_line(line), None);
}

#[test]
fn malformed_json_decodes_to_none() {
    assert_eq!(decode_line("not json"), None);
    assert_eq!(decode_line(""), None);
    assert_eq!(decode_line("{\"type\":"), None);
}

#[test]
fn missing_type_field_decodes_to_none() {
    assert_eq!(decode_line(r#"{"message":{}}"#), None);
}

#[test]
fn multi_block_fixture_lines_all_decode_to_the_same_message_id_and_usage() {
    for line in MULTI_BLOCK_MESSAGE_FIXTURE {
        assert_eq!(
            decode_line(line),
            Some(TranscriptFact::Assistant {
                message_id: "msg_dup".to_owned(),
                model: Some("claude-sonnet-5".to_owned()),
                usage: usage(100, 50, 0, 0),
            })
        );
    }
}
