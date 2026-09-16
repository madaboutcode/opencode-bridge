//! Decoding one transcript line into facts — `tasks/2026-09-16-session-
//! metadata/design.md`'s "Placement" section, mechanism (b).
//!
//! A pure function over one line of text: no file handle, no session
//! identity, no fold/accumulation. It knows the two transcript line shapes
//! the design's "Verified facts" section evidences — `assistant` (carries
//! `message.id`/`message.model`/`message.usage`) and `ai-title` (carries
//! `aiTitle`) — and nothing else. Every other `type` value, and every
//! malformed line, decodes to `None`: a transcript line the adapter cannot
//! parse is dropped the same way an unrecognized hook field is (`hook.rs`'s
//! own discipline), never retried or treated as an error.
//!
//! CONTRACT: transcript_decode (design.md "Placement", "Verified facts";
//! `docs/specs/dashboard/claude.md` R14's "only... title, model identifier,
//! and token counts" boundary)
//!
//! GUARANTEES:
//!   - Extracts only the three permitted facts (title, model, token counts)
//!     plus the `message.id` needed to fold usage correctly (design rule 3).
//!     No message text, tool input, or tool output is ever read out of a
//!     line, even transiently — this function never looks at any other key.
//!   - Malformed JSON, an unrecognized `type`, or a recognized `type`
//!     missing a required sub-field decodes to `None`, never a panic.
//!
//! EXPECTS:
//!   - One complete line (the trailing newline already stripped by
//!     `transcript_tail`), UTF-8, lossily-decoded bytes are acceptable input
//!     — a line broken by lossy decoding simply fails to parse as JSON and
//!     decodes to `None`.
//!
//! DOES NOT:
//!   - Read a file, retain any line's raw JSON, or know what a session or a
//!     subagent is.

use serde_json::Value;

use crate::snapshot::Usage;

/// One fact learned from a single transcript line.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum TranscriptFact {
    /// One `assistant` line: the whole API call's usage, stamped identically
    /// on every content-block line of the same `message.id` (design rule 3
    /// — this is why folding is keyed by `message_id`, never summed
    /// per-line). `model` is `None` when the line itself omits it, which
    /// `TranscriptFold` treats as "no update," never a reset to unknown.
    Assistant {
        message_id: String,
        model: Option<String>,
        usage: Usage,
    },
    /// One `ai-title` line. Re-emitted many times per session as the title
    /// evolves (design's "Verified facts") — last one decoded wins, enforced
    /// by the fold, not here.
    AiTitle(String),
}

/// Decodes one transcript line, or returns `None` for anything this module
/// does not need to understand (see the module CONTRACT).
pub(crate) fn decode_line(line: &str) -> Option<TranscriptFact> {
    let raw: Value = serde_json::from_str(line).ok()?;
    match raw.get("type").and_then(Value::as_str)? {
        "assistant" => decode_assistant(&raw),
        "ai-title" => {
            let title = raw.get("aiTitle").and_then(Value::as_str)?;
            Some(TranscriptFact::AiTitle(title.to_owned()))
        }
        _ => None,
    }
}

fn decode_assistant(raw: &Value) -> Option<TranscriptFact> {
    let message = raw.get("message")?;
    let message_id = message.get("id").and_then(Value::as_str)?.to_owned();
    let model = message
        .get("model")
        .and_then(Value::as_str)
        .map(str::to_owned);
    let usage_raw = message.get("usage")?;
    // FALLBACK-OK: real Anthropic `usage` objects omit a cache sub-field
    // entirely when that bucket didn't apply to the call (e.g. no
    // cache-read/-creation activity) rather than sending an explicit zero —
    // absence here means "none of this kind," which zero already means
    // arithmetically for a token count, not a guess standing in for an
    // unread fact.
    let token_count = |key: &str| usage_raw.get(key).and_then(Value::as_u64).unwrap_or(0);
    let usage = Usage {
        input_tokens: token_count("input_tokens"),
        output_tokens: token_count("output_tokens"),
        cache_read_tokens: token_count("cache_read_input_tokens"),
        cache_creation_tokens: token_count("cache_creation_input_tokens"),
        // Claude counts extended-thinking tokens inside output_tokens
        // (`snapshot.rs`'s `Usage::reasoning_tokens` doc comment) — there is
        // no distinct Claude transcript field for this bucket.
        reasoning_tokens: 0,
    };
    Some(TranscriptFact::Assistant {
        message_id,
        model,
        usage,
    })
}

/// Measured fact behind design rule 3: Claude Code writes one assistant
/// message as several transcript lines (one per content block), each
/// stamped with the *whole* call's usage. This is what a real multi-block
/// message looks like on the wire — three lines, one `message.id`,
/// identical usage on each. `pub(crate)` (not test-submodule-private) so
/// both this module's own fold-shape tests and `transcript_state_tests.rs`'s
/// no-inflation test share one fixture instead of two drifting copies.
#[cfg(test)]
pub(crate) const MULTI_BLOCK_MESSAGE_FIXTURE: [&str; 3] = [
    r#"{"type":"assistant","message":{"id":"msg_dup","model":"claude-sonnet-5","usage":{"input_tokens":100,"output_tokens":50,"cache_read_input_tokens":0,"cache_creation_input_tokens":0}}}"#,
    r#"{"type":"assistant","message":{"id":"msg_dup","model":"claude-sonnet-5","usage":{"input_tokens":100,"output_tokens":50,"cache_read_input_tokens":0,"cache_creation_input_tokens":0}}}"#,
    r#"{"type":"assistant","message":{"id":"msg_dup","model":"claude-sonnet-5","usage":{"input_tokens":100,"output_tokens":50,"cache_read_input_tokens":0,"cache_creation_input_tokens":0}}}"#,
];

#[cfg(test)]
#[path = "transcript_decode_tests.rs"]
mod tests;
