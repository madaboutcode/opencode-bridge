//! Versioned wire decoding for the Claude hook envelope — `docs/specs/dashboard/
//! claude.md` R15-R15.1, [`crate::claude::DESIGN.md`].
//!
//! `hook`'s module writes one bounded, newline-delimited, versioned JSON
//! envelope per accepted activity event (R13/R14's fifteen-event allowlist).
//! This module is the receiving half of that contract: the listener reads one
//! line from the Unix socket and calls [`decode_envelope`], which validates
//! the protocol version, the exact `hook`-allowlisted record fields for
//! whichever of the fifteen event kinds the line carries, and every value
//! bound, before constructing the typed [`ClaudeIpcEnvelope`] that
//! [`crate::claude::state`] and [`crate::claude::ClaudeAdapter`] consume. Raw
//! JSON lives only inside a transient `serde_json::Value` scoped to one call
//! and is dropped before anything else runs (`claude.md` R14: never retain
//! the raw value).
//!
//! The decoder never reads an unallowlisted key or value, so an envelope that
//! somehow carries extra fields (which `hook`'s serializer itself never emits)
//! decodes to the same typed record — the extras are ignored, not retained.
//!
//! CONTRACT: ClaudeIpcWireDecoder (`docs/specs/dashboard/claude.md`
//! R13-R15.1; `crates/dashboard/src/claude/DESIGN.md`)
//!
//! GUARANTEES:
//!   - [`decode_envelope`] turns exactly one bounded, newline-delimited
//!     `hook`-produced envelope into a typed `ClaudeIpcEnvelope` when the wire
//!     carries protocol version 1 and the R13/R14 record plus its bounded
//!     process identity. Older compatible frames without identity map to the
//!     explicit `MissingFromEnvelope` unknown reason.
//!   - Malformed or out-of-bounds process identity is rejected as an invalid
//!     envelope, never normalized into unknown.
//!   - Malformed JSON, a missing/wrong/unknown protocol version, an unknown
//!     event kind, and out-of-bounds values are rejected with a category-only
//!     [`DecodeError`] that never carries the rejected value or raw JSON.
//!   - `PermissionRequest.tool_use_id` is optional (`claude.md` R14): a
//!     captured real payload omits it entirely
//!     (`tasks/spikes/2026-09-08-question-tool-events.md`). Absent means no
//!     related tool is known downstream — `None`, never a synthesized id —
//!     and an absent value is not itself a bound violation; present, it is
//!     still validated against `MAX_LABEL_LEN` like every other label.
//!   - The transient `serde_json::Value` never escapes this module and never
//!     appears in state or logs.
//!   - `transcript_path` (`claude.md` R14, added 2026-09-16) is re-validated
//!     against its own path-sized bound on `SessionStart`/`SubagentStart`,
//!     the same defense-in-depth `hook`'s own labels already get here —
//!     `hook` never emits a value outside the bound, but this decoder does
//!     not trust that blindly.
//!
//! EXPECTS:
//!   - The listener to hand [`decode_envelope`] exactly one line (optionally
//!     newline-terminated) produced by `hook`'s `serialize_envelope`/
//!     `deliver_to`.
//!
//! FAILURE BEHAVIOR:
//!   - Every rejection returns `Err(DecodeError)` with only the category;
//!     callers log the category, never the payload. Neither `state` nor the
//!     adapter ever sees a partial or unvalidated envelope.
//!
//! DOES NOT:
//!   - Open sockets, touch Claude configuration or transcripts, retain raw
//!     JSON, or accept any protocol other than version 1.

use serde_json::Value;

use super::hook::{
    valid_process_identity, ClaudeEvent, ClaudeIpcEnvelope, ENVELOPE_PROTOCOL_VERSION, MAX_CWD_LEN,
    MAX_ENVELOPE_BYTES, MAX_LABEL_LEN, MAX_SESSION_ID_LEN, MAX_TRANSCRIPT_PATH_LEN,
};

/// Why a wire line was rejected. Category-only on purpose: the rejected
/// input's content must never appear in the error, in logs, or in state
/// (`claude.md` R14).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecodeError {
    /// Not valid JSON, a required allowlisted field is missing or mistyped,
    /// or an allowlisted metadata/label value is unverified (outside a
    /// closed set, or a label over its length bound).
    Malformed,
    /// `protocol_version` is present but not the sole supported version 1.
    UnknownVersion,
    /// The event `kind` is not one of the fifteen R13 allowlisted kinds.
    UnknownEvent,
    /// A value violates a hard identity bound: an empty session id or cwd,
    /// an oversized UTF-8 byte value, a line longer than `MAX_ENVELOPE_BYTES`
    /// or containing more than one newline, or a `received_at` outside the
    /// shared `Timestamp` range.
    OutOfBounds,
}

impl DecodeError {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Malformed => "malformed envelope",
            Self::UnknownVersion => "unknown protocol version",
            Self::UnknownEvent => "unknown event kind",
            Self::OutOfBounds => "out of bounds",
        }
    }
}

impl std::fmt::Display for DecodeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Decode one bounded, newline-delimited `hook`-produced envelope into its
/// typed form (`claude.md` R15/R15.1). This is the public decoder the
/// listener calls after reading one line from the socket.
///
/// The input is deserialized into a transient `serde_json::Value` strictly
/// for extraction — the same never-retain pattern `hook`'s own
/// `parse_hook_input` uses — and only allowlisted keys are ever read. The
/// original JSON and every rejected value are dropped before the typed
/// envelope is returned.
pub fn decode_envelope(line: &str) -> Result<ClaudeIpcEnvelope, DecodeError> {
    // Hard frame bound first: a line over the serialized-envelope cap is
    // rejected before any parsing, matching `hook`'s own MAX_ENVELOPE_BYTES
    // serializer bound (which includes the trailing newline).
    if line.len() > MAX_ENVELOPE_BYTES {
        return Err(DecodeError::OutOfBounds);
    }
    // One optional trailing newline; anything else must be a single line.
    let body = line.strip_suffix('\n').unwrap_or(line);
    if body.as_bytes().contains(&b'\n') {
        return Err(DecodeError::OutOfBounds);
    }

    let raw: Value = serde_json::from_str(body).map_err(|_| DecodeError::Malformed)?;

    let protocol_version = raw
        .get("protocol_version")
        .and_then(Value::as_u64)
        .ok_or(DecodeError::Malformed)?;
    if protocol_version != u64::from(ENVELOPE_PROTOCOL_VERSION) {
        return Err(DecodeError::UnknownVersion);
    }

    let event = raw
        .get("record")
        .and_then(Value::as_object)
        .and_then(|record| record.get("event"))
        .and_then(Value::as_object)
        .ok_or(DecodeError::Malformed)?;
    let kind = event
        .get("kind")
        .and_then(Value::as_str)
        .ok_or(DecodeError::Malformed)?;
    if !is_known_kind(kind) {
        return Err(DecodeError::UnknownEvent);
    }

    let envelope: ClaudeIpcEnvelope =
        serde_json::from_value(raw).map_err(|_| DecodeError::Malformed)?;
    validate_bounds(&envelope)
}

fn is_known_kind(kind: &str) -> bool {
    matches!(
        kind,
        "session_start"
            | "user_prompt_submit"
            | "pre_tool_use"
            | "post_tool_use"
            | "post_tool_use_failure"
            | "permission_request"
            | "permission_denied"
            | "elicitation"
            | "elicitation_result"
            | "notification"
            | "stop"
            | "stop_failure"
            | "subagent_start"
            | "subagent_stop"
            | "session_end"
    )
}

fn validate_bounds(envelope: &ClaudeIpcEnvelope) -> Result<ClaudeIpcEnvelope, DecodeError> {
    let record = &envelope.record;
    if !valid_session_id(&record.session_id) || !valid_cwd(&record.cwd) {
        return Err(DecodeError::OutOfBounds);
    }
    if !valid_process_identity(&record.process_identity) {
        return Err(DecodeError::OutOfBounds);
    }
    if record.received_at.0 > i64::MAX as u64 {
        return Err(DecodeError::OutOfBounds);
    }
    let valid_label = |value: &str| value.len() <= MAX_LABEL_LEN;
    // `transcript_path` is sized like `cwd`, not a label (`claude.md` R14's
    // "(path)" bound) — re-validated here for the same defense-in-depth
    // reason the labels below are: `hook` never emits a value outside this
    // bound, but the decoder does not trust that blindly.
    let valid_transcript_path =
        |value: &str| !value.trim().is_empty() && value.len() <= MAX_TRANSCRIPT_PATH_LEN;
    let labels_valid = match &record.event {
        ClaudeEvent::SessionStart {
            transcript_path, ..
        } => transcript_path
            .as_ref()
            .map_or(true, |value| valid_transcript_path(value)),
        ClaudeEvent::UserPromptSubmit { .. } => true,
        ClaudeEvent::PreToolUse {
            tool_name,
            tool_use_id,
            prompt_id,
            agent_id,
            agent_type,
            ..
        }
        | ClaudeEvent::PostToolUse {
            tool_name,
            tool_use_id,
            prompt_id,
            agent_id,
            agent_type,
            ..
        } => {
            valid_label(tool_name)
                && valid_label(tool_use_id)
                && prompt_id.as_ref().map_or(true, |value| valid_label(value))
                && agent_id.as_ref().map_or(true, |value| valid_label(value))
                && agent_type.as_ref().map_or(true, |value| valid_label(value))
        }
        ClaudeEvent::PostToolUseFailure {
            tool_name,
            tool_use_id,
            error_type,
            agent_id,
            agent_type,
            ..
        } => {
            valid_label(tool_name)
                && valid_label(tool_use_id)
                && error_type.as_ref().map_or(true, |value| valid_label(value))
                && agent_id.as_ref().map_or(true, |value| valid_label(value))
                && agent_type.as_ref().map_or(true, |value| valid_label(value))
        }
        ClaudeEvent::PermissionRequest {
            tool_name,
            tool_use_id,
            prompt_id,
            ..
        } => {
            valid_label(tool_name)
                && tool_use_id
                    .as_ref()
                    .map_or(true, |value| valid_label(value))
                && prompt_id.as_ref().map_or(true, |value| valid_label(value))
        }
        ClaudeEvent::PermissionDenied {
            tool_name,
            tool_use_id,
            ..
        } => valid_label(tool_name) && valid_label(tool_use_id),
        ClaudeEvent::Elicitation {
            tool_use_id,
            server_name,
            ..
        }
        | ClaudeEvent::ElicitationResult {
            tool_use_id,
            server_name,
            ..
        } => valid_label(tool_use_id) && valid_label(server_name),
        ClaudeEvent::Notification {
            notification_type,
            prompt_id,
            ..
        } => {
            notification_type
                .as_ref()
                .map_or(true, |value| valid_label(value))
                && prompt_id.as_ref().map_or(true, |value| valid_label(value))
        }
        ClaudeEvent::Stop {
            agent_id,
            agent_type,
            ..
        } => {
            agent_id.as_ref().map_or(true, |value| valid_label(value))
                && agent_type.as_ref().map_or(true, |value| valid_label(value))
        }
        ClaudeEvent::StopFailure { error_type } => {
            error_type.as_ref().map_or(true, |value| valid_label(value))
        }
        ClaudeEvent::SubagentStart {
            agent_id,
            agent_type,
            transcript_path,
            ..
        } => {
            valid_label(agent_id)
                && agent_type.as_ref().map_or(true, |value| valid_label(value))
                && transcript_path
                    .as_ref()
                    .map_or(true, |value| valid_transcript_path(value))
        }
        ClaudeEvent::SubagentStop {
            agent_id,
            agent_type,
            stop_reason,
            ..
        } => {
            valid_label(agent_id)
                && agent_type.as_ref().map_or(true, |value| valid_label(value))
                && stop_reason
                    .as_ref()
                    .map_or(true, |value| valid_label(value))
        }
        ClaudeEvent::SessionEnd { .. } => true,
    };
    if !labels_valid {
        return Err(DecodeError::OutOfBounds);
    }
    Ok(envelope.clone())
}

fn valid_session_id(value: &str) -> bool {
    !value.trim().is_empty() && value.len() <= MAX_SESSION_ID_LEN
}

fn valid_cwd(value: &str) -> bool {
    !value.trim().is_empty() && value.len() <= MAX_CWD_LEN
}

#[cfg(test)]
#[path = "wire_tests.rs"]
mod tests;
