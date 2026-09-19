//! Claude hook ingress — `docs/specs/dashboard/claude.md` R13-R16.
//!
//! The privacy-critical front door for Claude monitoring. A user-configured
//! Claude Code command hook (R11-R12) launches this helper, which receives
//! one hook event as JSON, parses it against a strict evidence-backed
//! allowlist, discards every non-allowlisted field, and writes one bounded
//! versioned newline-delimited envelope to a user-scoped Unix socket.
//! Delivery is best-effort: any listener problem (absent, stale, restarting,
//! full) is a logged drop, never a failure that could affect Claude (R16).
//!
//! The allowlist is the fifteen-event activity contract sealed 2026-09-05 and
//! widened in its advisor-reviewed round 2 against the published Claude Code
//! hooks reference (<https://code.claude.com/docs/en/hooks>) and a live
//! capture from this repository's own session (`tasks/2026-09-05-claude-
//! dashboard-activity-capture.spec-delta.md`): an event is accepted only if
//! it answers one of three questions (`claude.md` R13) — is it alive and
//! what is it doing (**SessionStart**, **UserPromptSubmit**, **PreToolUse**,
//! **PostToolUse**, **SubagentStart**), does it need me and has that cleared
//! (**PermissionRequest**, **PermissionDenied**, **Elicitation**,
//! **ElicitationResult**, **Notification**), or did it finish and how
//! (**Stop**, **StopFailure**, **SessionEnd**, **SubagentStop**,
//! **PostToolUseFailure**). Every other event (`TaskCreated`, `ConfigChange`,
//! `WorktreeCreate`, `PreCompact`, ...) is a silent no-op here (`claude.md`
//! R13).
//!
//! This module is self-contained on purpose: `tests/claude_ingress.rs`
//! compiles it directly via `#[path]` so the ingress boundary is
//! actually-compiled, actually-executed Cargo test coverage independent of
//! the rest of the crate. It must not depend on any other dashboard module
//! (`code-quality`'s encapsulation rule); `claude::state` maps these records
//! into the shared snapshot types.
//!
//! CONTRACT: ClaudeHookIngress (see docs/specs/dashboard/claude.md R13-R16)
//!
//! GUARANTEES:
//!   - Only the fifteen R13 events are accepted; any other hook event name is
//!     dropped with no output (R13).
//!   - Every accepted record carries the direct hook-parent process identity
//!     captured by `agentgrid claude-hook`, or an explicit bounded unknown
//!     reason. No ancestor walk or PID guess is performed (R14/R15).
//!   - Identity capture uses the OS parent query and an immediate Darwin birth
//!     sample; a parent race or unsupported shell/pipeline shape is unknown.
//!   - A field marked "(bounded)" in R14 (`prompt`, `tool_input`,
//!     `tool_response`, `error`, `notification_message`, `agent_prompt`,
//!     `last_assistant_message`, `denial_reason`, `elicitation_request`,
//!     `user_response`) is truncated at a valid UTF-8 boundary at
//!     `MAX_FIELD_BYTES` with a trailing truncation marker when it is
//!     longer — truncated, never dropped whole (R14/R15). `tool_input` and
//!     a non-string `tool_response` (R14: "bounded JSON value: object or
//!     string") are serialized to compact JSON text before the same bound
//!     applies; a string `tool_response` is bounded directly. Neither is
//!     parsed back into structured data anywhere downstream.
//!   - `transcript_path` (R14, "(path)", added 2026-09-16) crosses on
//!     `SessionStart`/`SubagentStart` only. Missing, null, the wrong JSON
//!     type, empty, or longer than `MAX_TRANSCRIPT_PATH_LEN` UTF-8 bytes all
//!     yield `None` — unlike a label or bounded field, none of them costs
//!     more than this one field, never the whole event (R14/R15's path
//!     field-drop rule). Never truncated: a truncated path names a
//!     different file, or none at all.
//!   - `PermissionRequest.tool_use_id` is optional (R14: "optional
//!     `tool_use_id` (label when present)"). Absent in real captured
//!     payloads (`tasks/spikes/2026-09-08-question-tool-events.md`); stored
//!     as `None`, never a synthesized id.
//!   - `Notification`'s text field is read from the raw payload key
//!     `message` (the real Claude hook field name), stored as
//!     `notification_message` in the typed record.
//!   - A short opaque label (`tool_name`, `tool_use_id`, `prompt_id`, `agent_id`,
//!     `agent_type`, `notification_type`, `error_type`, `stop_reason`,
//!     `server_name`) longer than `MAX_LABEL_LEN`, or missing when
//!     its event requires it, drops the whole event (R14). `source`/`reason`
//!     remain closed enums validated against their documented value sets.
//!   - Every value is bounded; out-of-bound or malformed input is dropped
//!     before anything is serialized or sent (R15).
//!   - Delivery never blocks longer than the single R16 deadline, which
//!     covers socket-path resolution, filesystem metadata, connect, and
//!     write together, and never returns a failure a hook should
//!     propagate (R16).
//!
//! EXPECTS:
//!   - `parse_hook_input` receives the full hook payload as UTF-8 text.
//!   - `deliver` / `deliver_to` are only called with records produced by
//!     `parse_hook_input`.
//!
//! FAILURE BEHAVIOR:
//!   - Malformed JSON, unknown events, oversized input, or invalid
//!     IDs/paths/labels -> `Dropped(reason)`; nothing is sent and only the
//!     category is logged, never payload content.
//!   - Missing/unavailable/full listener -> a non-`Sent` `DeliveryOutcome`,
//!     all of which the helper treats as success.
//!
//!   - `transcript_path` (R14/R15, added 2026-09-16, a "(path)" field) is
//!     forwarded on exactly `SessionStart` and `SubagentStart`, sized like
//!     `cwd` (4096 UTF-8 bytes) rather than a label, and never truncated: a
//!     value over the bound, empty, or the wrong JSON type drops only this
//!     field — every other field on the same event still crosses — never
//!     the whole event the way an oversized label does. This module never
//!     opens the path itself; it only carries the string through.
//!
//! DOES NOT:
//!   - Read, write, or consult Claude configuration, or ever open a
//!     transcript file itself — forwarding `transcript_path` (below) is
//!     carrying a string, not reading the file it names.
//!   - Ever read or forward `agent_transcript_path` under any event, even
//!     though every hook payload carries it (R14/R17) — unlike
//!     `transcript_path`, this field never crosses at all.
//!   - Forward any field not named in R14's per-event table, or parse
//!     `tool_input`/`tool_response` back into structured data.
//!   - Implement a listener, retry, persistent state, or exit-code policy
//!     (those belong to the runtime/adapter wiring).

use std::env;
use std::io::ErrorKind;
use std::os::unix::fs::FileTypeExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::io::AsyncWriteExt;
use tokio::net::UnixStream;
use tokio::time::timeout;

/// Wire protocol version carried by every envelope (`claude.md` R15).
pub const ENVELOPE_PROTOCOL_VERSION: u32 = 1;

/// Maximum size of a hook payload this parser will consider (bytes).
/// Larger inputs are dropped as oversized — before any parsing — so a
/// bloated or hostile payload can never make us work on it. Raised from
/// 64 KiB, then 256 KiB, now 2 MiB (advisor review round 2): a bounded
/// field's *raw*, untruncated size can legitimately be several hundred KiB
/// (e.g. a `Read` of a large file), and the parser must be able to read a
/// payload that big before it can truncate anything out of it — the old
/// 256 KiB cap could still whole-drop a payload R14's own truncation was
/// designed to handle (`claude.md` R15).
pub const MAX_HOOK_INPUT_BYTES: usize = 2 * 1024 * 1024;

/// Maximum size of a serialized envelope (UTF-8 bytes, including its newline).
/// Field bounds are checked before serialization, but JSON escaping can make
/// a field-bounded record exceed this separate wire bound. Raised from
/// 8 KiB: the largest event, `PostToolUse`, carries two bounded fields plus
/// labels (`claude.md` R15).
pub const MAX_ENVELOPE_BYTES: usize = 24 * 1024;

/// Maximum UTF-8 byte length of a session id (`claude.md` R15). Observed ids
/// are UUIDs (36 characters); the bound is deliberately looser so a future Claude id
/// format does not break ingress, but it is still hard.
pub const MAX_SESSION_ID_LEN: usize = 128;

/// Maximum UTF-8 byte length of a working-directory path (`claude.md` R15).
pub const MAX_CWD_LEN: usize = 4096;

/// Truncation cap for every R14 field marked "(bounded)" — `prompt`,
/// `tool_input` (after JSON serialization), `tool_response`, `error`,
/// `notification_message`, `agent_prompt`, `last_assistant_message`
/// (`claude.md` R14/R15). Content past this cap is cut, never dropped whole.
pub const MAX_FIELD_BYTES: usize = 4096;

/// Maximum UTF-8 byte length of a crossed `transcript_path` (`claude.md`
/// R14/R15, added 2026-09-16) — sized like `cwd`'s path bound, not a label:
/// Claude Code builds this path by flattening the project directory into one
/// filename component, so its length tracks project nesting depth, not tool
/// or agent name length. Unlike every other oversized field in this file,
/// exceeding this bound drops only the field, never the whole event.
pub const MAX_TRANSCRIPT_PATH_LEN: usize = 4096;

/// Length bound for an opaque short label — `tool_name`, `tool_use_id`,
/// `agent_id`, `agent_type`, `notification_type`, `error_type`,
/// `stop_reason` (`claude.md` R14). These are documented with
/// "e.g." (open-ended) rather than a closed value set, unlike
/// `source`/`reason`, so they are validated by length alone. A label beyond
/// this bound, or missing where its event requires it, drops the whole
/// event — never truncated.
pub const MAX_LABEL_LEN: usize = 256;
/// Maximum UTF-8 byte length of a Darwin process birth identity (`claude.md`
/// R14/R15). `ps lstart` is treated as an opaque start-time token: it is
/// compared for equality, never parsed into a dashboard timestamp.
pub const MAX_PROCESS_BIRTH_ID_LEN: usize = 64;

/// Trailing marker appended to a "(bounded)" field cut at [`MAX_FIELD_BYTES`]
/// (`claude.md` R14).
pub const TRUNCATION_MARKER: &str = "…[truncated]";

/// Best-effort delivery: the single deadline for one entire hook delivery
/// attempt (`claude.md` R16). Socket-path resolution, filesystem metadata
/// (including `symlink_metadata`), connect, and write all share this one
/// budget, so blocking work can never exceed it. Chosen as the former
/// connect+write allowances combined, preserving the "a hook never waits
/// half a second for delivery" promise.
pub const DELIVERY_TIMEOUT: Duration = Duration::from_millis(500);

/// Environment variable that overrides the user-scoped socket path
/// (`claude.md` R15). The only configuration this module ever reads.
pub const SOCKET_ENV_VAR: &str = "DASHBOARD_CLAUDE_SOCKET";

/// Local time a hook payload was received, Unix epoch milliseconds. The
/// record's only timestamp — never a Claude transcript timestamp
/// (`claude.md` R14: only local receipt time crosses the boundary).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ReceivedAt(pub u64);

impl ReceivedAt {
    pub fn now() -> Self {
        let millis = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock is before the Unix epoch")
            .as_millis() as u64;
        ReceivedAt(millis)
    }

    pub fn epoch_millis(self) -> u64 {
        self.0
    }
}

/// Session-start source (`claude.md` R13/R14). Values from the T01c
/// evidence baseline (`redacted-schemas.md`): `startup` was directly
/// observed; the rest are documented values of the same closed enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionStartSource {
    Startup,
    Resume,
    Clear,
    Compact,
    Fork,
}

impl SessionStartSource {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "startup" => Some(Self::Startup),
            "resume" => Some(Self::Resume),
            "clear" => Some(Self::Clear),
            "compact" => Some(Self::Compact),
            "fork" => Some(Self::Fork),
            _ => None,
        }
    }

    #[allow(dead_code)]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Startup => "startup",
            Self::Resume => "resume",
            Self::Clear => "clear",
            Self::Compact => "compact",
            Self::Fork => "fork",
        }
    }
}

/// Session-end reason (`claude.md` R13/R14). Values from the T01c evidence
/// baseline (EVIDENCE.md S4): `other` was observed; `clear`, `resume`,
/// `logout`, `prompt_input_exit` are the documented siblings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionEndReason {
    Clear,
    Resume,
    Logout,
    PromptInputExit,
    Other,
}

impl SessionEndReason {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "clear" => Some(Self::Clear),
            "resume" => Some(Self::Resume),
            "logout" => Some(Self::Logout),
            "prompt_input_exit" => Some(Self::PromptInputExit),
            "other" => Some(Self::Other),
            _ => None,
        }
    }

    #[allow(dead_code)]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Clear => "clear",
            Self::Resume => "resume",
            Self::Logout => "logout",
            Self::PromptInputExit => "prompt_input_exit",
            Self::Other => "other",
        }
    }
}

/// An allowlisted Claude hook event (`claude.md` R13/R14). Every field on
/// every variant is exactly one named in R14's per-event table — nothing
/// else ever gets this far. Fields marked "(bounded)" in R14 are already
/// truncated by the time they reach here; short labels are already
/// length-validated.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ClaudeEvent {
    SessionStart {
        #[serde(skip_serializing_if = "Option::is_none")]
        source: Option<SessionStartSource>,
        /// The session's own transcript file (`claude.md` R14 "(path)",
        /// added 2026-09-16). `None` covers both "not carried" and "dropped
        /// for being empty/oversized" — this record never distinguishes
        /// them, matching every other optional field in this module.
        #[serde(skip_serializing_if = "Option::is_none")]
        transcript_path: Option<String>,
    },
    UserPromptSubmit {
        prompt: String,
    },
    PreToolUse {
        tool_name: String,
        tool_use_id: String,
        tool_input: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        prompt_id: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        agent_id: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        agent_type: Option<String>,
    },
    PostToolUse {
        tool_name: String,
        tool_use_id: String,
        tool_input: String,
        tool_response: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        prompt_id: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        agent_id: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        agent_type: Option<String>,
    },
    PostToolUseFailure {
        tool_name: String,
        tool_use_id: String,
        tool_input: String,
        error: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        error_type: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        agent_id: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        agent_type: Option<String>,
    },
    PermissionRequest {
        tool_name: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        tool_use_id: Option<String>,
        tool_input: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        prompt_id: Option<String>,
    },
    PermissionDenied {
        tool_name: String,
        tool_use_id: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        denial_reason: Option<String>,
    },
    Elicitation {
        tool_use_id: String,
        server_name: String,
        elicitation_request: String,
    },
    ElicitationResult {
        tool_use_id: String,
        server_name: String,
        user_response: String,
    },
    Notification {
        #[serde(skip_serializing_if = "Option::is_none")]
        notification_type: Option<String>,
        #[serde(alias = "message")]
        notification_message: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        prompt_id: Option<String>,
    },
    Stop {
        last_assistant_message: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        agent_id: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        agent_type: Option<String>,
    },
    StopFailure {
        #[serde(skip_serializing_if = "Option::is_none")]
        error_type: Option<String>,
    },
    SubagentStart {
        agent_id: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        agent_type: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        agent_prompt: Option<String>,
        /// The *parent* session's transcript path (`claude.md` R14
        /// "(path)", added 2026-09-16) — the only one Claude's hook payload
        /// gives at this moment. The adapter derives the child's own
        /// transcript path from this value; see `claude::mapper`.
        #[serde(skip_serializing_if = "Option::is_none")]
        transcript_path: Option<String>,
    },
    SubagentStop {
        agent_id: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        agent_type: Option<String>,
        last_assistant_message: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        stop_reason: Option<String>,
    },
    SessionEnd {
        #[serde(skip_serializing_if = "Option::is_none")]
        reason: Option<SessionEndReason>,
    },
}

impl ClaudeEvent {
    /// Stable wire label for this event kind (`claude.md` R15 envelope).
    #[allow(dead_code)]
    pub fn kind(&self) -> &'static str {
        match self {
            Self::SessionStart { .. } => "session_start",
            Self::UserPromptSubmit { .. } => "user_prompt_submit",
            Self::PreToolUse { .. } => "pre_tool_use",
            Self::PostToolUse { .. } => "post_tool_use",
            Self::PostToolUseFailure { .. } => "post_tool_use_failure",
            Self::PermissionRequest { .. } => "permission_request",
            Self::PermissionDenied { .. } => "permission_denied",
            Self::Elicitation { .. } => "elicitation",
            Self::ElicitationResult { .. } => "elicitation_result",
            Self::Notification { .. } => "notification",
            Self::Stop { .. } => "stop",
            Self::StopFailure { .. } => "stop_failure",
            Self::SubagentStart { .. } => "subagent_start",
            Self::SubagentStop { .. } => "subagent_stop",
            Self::SessionEnd { .. } => "session_end",
        }
    }

    /// The subagent identity this event carries, when any (`claude.md`
    /// R14). `None` means the event targets the top-level session — the
    /// same rule `claude::state` uses to route between a top-level session
    /// and a tracked subagent session.
    pub fn agent_id(&self) -> Option<&str> {
        match self {
            Self::PreToolUse { agent_id, .. }
            | Self::PostToolUse { agent_id, .. }
            | Self::PostToolUseFailure { agent_id, .. }
            | Self::Stop { agent_id, .. } => agent_id.as_deref(),
            Self::SubagentStart { agent_id, .. } | Self::SubagentStop { agent_id, .. } => {
                Some(agent_id.as_str())
            }
            _ => None,
        }
    }

    /// The `tool_use_id` this event carries, when any (`claude.md` R14).
    /// Drives the generic exit-path rule in `claude::state`: any accepted
    /// event whose `tool_use_id` matches a tracked session's pending
    /// permission/elicitation clears that pending state and returns
    /// attention to `Running`, regardless of which specific event kind
    /// carries it — not a hardcoded "the next PreToolUse clears it"
    /// assumption, which is wrong (a tool's own `PreToolUse` for a given
    /// `tool_use_id` fires *before* the permission check, never after).
    pub fn tool_use_id(&self) -> Option<&str> {
        match self {
            Self::PreToolUse { tool_use_id, .. }
            | Self::PostToolUse { tool_use_id, .. }
            | Self::PostToolUseFailure { tool_use_id, .. }
            | Self::PermissionDenied { tool_use_id, .. }
            | Self::Elicitation { tool_use_id, .. }
            | Self::ElicitationResult { tool_use_id, .. } => Some(tool_use_id.as_str()),
            // Captured real payloads carry no `tool_use_id` for this event
            // (`tasks/spikes/2026-09-08-question-tool-events.md`), unlike
            // every other tool_use_id-bearing event above (`claude.md` R14).
            Self::PermissionRequest { tool_use_id, .. } => tool_use_id.as_deref(),

            _ => None,
        }
    }
}

/// Why process identity could not be captured at the hook boundary. These are
/// intentional, bounded failures and therefore remain explicit on the wire.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IdentityUnknownReason {
    ParentUnavailable,
    UnsupportedParent,
    ParentChanged,
    BirthSampleUnavailable,
    UnsupportedPlatform,
    MissingFromEnvelope,
}

/// The exact process identity observed by `agentgrid claude-hook`, or an
/// explicit capture failure. A PID without a birth token is never considered
/// identity evidence.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum ProcessIdentity {
    Known { pid: u32, birth: String },
    Unknown { reason: IdentityUnknownReason },
}

impl Default for ProcessIdentity {
    fn default() -> Self {
        Self::Unknown {
            reason: IdentityUnknownReason::MissingFromEnvelope,
        }
    }
}
#[allow(dead_code)]
impl ProcessIdentity {
    pub fn known(pid: u32, birth: impl Into<String>) -> Self {
        Self::Known {
            pid,
            birth: birth.into(),
        }
    }

    pub fn is_known(&self) -> bool {
        matches!(self, Self::Known { .. })
    }
}

/// Capture the direct Claude parent and an immediate Darwin process-birth
/// sample. This deliberately performs no ancestor walk: a pipeline/shell
#[allow(dead_code)]
pub fn capture_process_identity() -> ProcessIdentity {
    #[cfg(not(unix))]
    {
        return ProcessIdentity::Unknown {
            reason: IdentityUnknownReason::UnsupportedPlatform,
        };
    }

    #[cfg(unix)]
    {
        let parent_pid = unsafe { getppid() };
        if parent_pid <= 1 {
            return ProcessIdentity::Unknown {
                reason: IdentityUnknownReason::ParentUnavailable,
            };
        }
        let pid = parent_pid as u32;
        let Some((birth, command)) = sample_parent(pid) else {
            return ProcessIdentity::Unknown {
                reason: IdentityUnknownReason::BirthSampleUnavailable,
            };
        };
        // Command name is corroboration only. It is used here to reject the
        // known unsupported pipeline shape, never to establish identity.
        if is_shell_command(&command) {
            return ProcessIdentity::Unknown {
                reason: IdentityUnknownReason::UnsupportedParent,
            };
        }
        if unsafe { getppid() } != parent_pid {
            return ProcessIdentity::Unknown {
                reason: IdentityUnknownReason::ParentChanged,
            };
        }
        ProcessIdentity::known(pid, birth)
    }
}

#[cfg(unix)]
#[allow(dead_code)]
extern "C" {
    fn getppid() -> i32;
}

#[cfg(unix)]
#[allow(dead_code)]
fn sample_parent(pid: u32) -> Option<(String, String)> {
    let birth = Command::new("/bin/ps")
        .args(["-p", &pid.to_string(), "-o", "lstart="])
        .output()
        .ok()
        .filter(|output| output.status.success())
        .and_then(|output| {
            let value = String::from_utf8(output.stdout).ok()?;
            let value = value.trim().to_owned();
            (!value.is_empty() && value.len() <= MAX_PROCESS_BIRTH_ID_LEN).then_some(value)
        })?;
    let command = Command::new("/bin/ps")
        .args(["-p", &pid.to_string(), "-o", "comm="])
        .output()
        .ok()
        .filter(|output| output.status.success())
        .and_then(|output| String::from_utf8(output.stdout).ok())
        .map(|value| value.trim().to_owned())?;
    if command.is_empty() {
        return None;
    }
    Some((birth, command))
}

#[cfg(unix)]
#[allow(dead_code)]
fn is_shell_command(command: &str) -> bool {
    let basename = command.rsplit('/').next().unwrap_or(command);
    matches!(
        basename,
        "sh" | "bash" | "zsh" | "fish" | "dash" | "ksh" | "tcsh"
    )
}

pub(crate) fn valid_process_identity(identity: &ProcessIdentity) -> bool {
    match identity {
        ProcessIdentity::Known { pid, birth } => {
            *pid > 1
                && *pid <= i32::MAX as u32
                && !birth.trim().is_empty()
                && birth.len() <= MAX_PROCESS_BIRTH_ID_LEN
        }
        ProcessIdentity::Unknown { .. } => true,
    }
}
/// The internal allowlisted record (`claude.md` R13-R15). Built only from
/// `parse_hook_input`; contains no `serde_json::Value` and no rejected field.
/// This is what `claude::state` maps into snapshot types.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClaudeHookRecord {
    pub session_id: String,
    pub cwd: String,
    pub event: ClaudeEvent,
    pub received_at: ReceivedAt,
    /// Captured by the short-lived hook command, not inferred by the adapter.
    #[serde(default)]
    pub process_identity: ProcessIdentity,
}

/// Versioned local IPC envelope (`claude.md` R15): one bounded JSON object,
/// newline-delimited on the wire, carrying a protocol version and one
/// record. No raw hook JSON is ever inside it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClaudeIpcEnvelope {
    pub protocol_version: u32,
    pub record: ClaudeHookRecord,
}

impl ClaudeIpcEnvelope {
    pub fn new(record: ClaudeHookRecord) -> Self {
        Self {
            protocol_version: ENVELOPE_PROTOCOL_VERSION,
            record,
        }
    }

    /// The wire form: one JSON object plus a trailing newline, when it fits
    /// the complete serialized-envelope bound.
    pub fn to_wire(&self) -> Result<String, EnvelopeSerializeError> {
        let mut out = serde_json::to_string(self)
            .expect("envelope serialization cannot fail: all fields are plain JSON values");
        out.push('\n');
        if out.len() > MAX_ENVELOPE_BYTES {
            return Err(EnvelopeSerializeError::Oversized);
        }
        Ok(out)
    }
}

/// Why a typed envelope could not be serialized for delivery. The error is
/// category-only so no rejected value can cross the hook boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnvelopeSerializeError {
    /// The complete escaped JSON frame, including its newline, exceeds R15.
    Oversized,
}

/// Serialize one record as its full envelope wire frame (JSON + newline).
/// Convenience for callers and tests that need the wire form directly.
pub fn serialize_envelope(record: &ClaudeHookRecord) -> Result<String, EnvelopeSerializeError> {
    ClaudeIpcEnvelope::new(record.clone()).to_wire()
}

/// Why a payload was dropped. Logging is category-only on purpose: the
/// rejected input's content must never appear in logs (`claude.md` R14).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DropReason {
    /// Not valid JSON, or missing a required allowlisted field.
    MalformedInput,
    /// Larger than `MAX_HOOK_INPUT_BYTES`, rejected before parsing.
    OversizedInput,
    /// A hook event name that is not in the R13 allowlist.
    UnknownEvent,
    /// Empty, whitespace-only, or longer than `MAX_SESSION_ID_LEN` UTF-8 bytes.
    InvalidSessionId,
    /// Empty, whitespace-only, or longer than `MAX_CWD_LEN` UTF-8 bytes.
    InvalidCwd,
    /// A closed-set metadata field (`source`, `reason`) carried a value
    /// outside its documented set, or the wrong JSON type.
    InvalidMetadata,
    /// An opaque short label (see `MAX_LABEL_LEN`'s doc comment) was longer
    /// than the bound, or the wrong JSON type.
    InvalidLabel,
    /// A known process identity violated its PID or birth-token bounds.
    InvalidProcessIdentity,
    /// The complete escaped envelope exceeds `MAX_ENVELOPE_BYTES`.
    OversizedEnvelope,
}

impl DropReason {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::MalformedInput => "malformed input",
            Self::OversizedInput => "oversized input",
            Self::UnknownEvent => "unknown event",
            Self::InvalidSessionId => "invalid session id",
            Self::InvalidCwd => "invalid cwd",
            Self::InvalidMetadata => "invalid metadata",
            Self::InvalidLabel => "invalid label",
            Self::InvalidProcessIdentity => "invalid process identity",
            Self::OversizedEnvelope => "oversized envelope",
        }
    }
}

/// Result of parsing one hook payload: an accepted allowlisted record, or a
/// dropped category. Dropped payloads must never reach `deliver*`.
#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(clippy::large_enum_variant)]
pub enum ParseOutcome {
    Accepted(ClaudeHookRecord),
    Dropped(DropReason),
}
/// Parse one Claude command-hook payload using an explicit process-identity
/// capture result. The command boundary supplies the result immediately after
/// querying its direct OS parent; unit callers can inject deterministic
/// fixtures without starting a process.
pub fn parse_hook_input_with_identity(
    input: &str,
    received_at: ReceivedAt,
    process_identity: ProcessIdentity,
) -> ParseOutcome {
    if input.len() > MAX_HOOK_INPUT_BYTES {
        return dropped(DropReason::OversizedInput);
    }
    let raw: Value = match serde_json::from_str(input) {
        Ok(value) => value,
        Err(_) => return dropped(DropReason::MalformedInput),
    };
    let event_name = match raw.get("hook_event_name").and_then(Value::as_str) {
        Some(name) => name,
        None => return dropped(DropReason::MalformedInput),
    };
    let event = match event_name {
        "SessionStart" => parse_session_start(&raw),
        "UserPromptSubmit" => parse_user_prompt_submit(&raw),
        "PreToolUse" => parse_pre_tool_use(&raw),
        "PostToolUse" => parse_post_tool_use(&raw),
        "PostToolUseFailure" => parse_post_tool_use_failure(&raw),
        "PermissionRequest" => parse_permission_request(&raw),
        "PermissionDenied" => parse_permission_denied(&raw),
        "Elicitation" => parse_elicitation(&raw),
        "ElicitationResult" => parse_elicitation_result(&raw),
        "Notification" => parse_notification(&raw),
        "Stop" => parse_stop(&raw),
        "StopFailure" => parse_stop_failure(&raw),
        "SubagentStart" => parse_subagent_start(&raw),
        "SubagentStop" => parse_subagent_stop(&raw),
        "SessionEnd" => parse_session_end(&raw),
        _ => return dropped(DropReason::UnknownEvent),
    };
    let event = match event {
        Ok(event) => event,
        Err(reason) => return dropped(reason),
    };
    let session_id = match raw.get("session_id").and_then(Value::as_str) {
        Some(value) if valid_session_id(value) => value.to_owned(),
        Some(_) => return dropped(DropReason::InvalidSessionId),
        None => return dropped(DropReason::MalformedInput),
    };
    let cwd = match raw.get("cwd").and_then(Value::as_str) {
        Some(value) if valid_cwd(value) => value.to_owned(),
        Some(_) => return dropped(DropReason::InvalidCwd),
        None => return dropped(DropReason::MalformedInput),
    };
    if !valid_process_identity(&process_identity) {
        return dropped(DropReason::InvalidProcessIdentity);
    }
    let record = ClaudeHookRecord {
        session_id,
        cwd,
        event,
        received_at,
        process_identity,
    };
    match serialize_envelope(&record) {
        Ok(_) => ParseOutcome::Accepted(record),
        Err(EnvelopeSerializeError::Oversized) => dropped(DropReason::OversizedEnvelope),
    }
}

/// Compatibility entry point for in-process callers. Older callers are
/// accepted with an explicit `MissingFromEnvelope` identity rather than an
/// implicit live-PID assumption.
pub fn parse_hook_input(input: &str, received_at: ReceivedAt) -> ParseOutcome {
    parse_hook_input_with_identity(input, received_at, ProcessIdentity::default())
}

/// Truncates `value` at a valid UTF-8 char boundary at or before
/// [`MAX_FIELD_BYTES`], appending [`TRUNCATION_MARKER`] when it was cut
/// (`claude.md` R14: a "(bounded)" field is truncated, never dropped whole).
fn bounded_text(value: &str) -> String {
    if value.len() <= MAX_FIELD_BYTES {
        return value.to_owned();
    }
    let mut cut = MAX_FIELD_BYTES;
    while cut > 0 && !value.is_char_boundary(cut) {
        cut -= 1;
    }
    let mut out = String::with_capacity(cut + TRUNCATION_MARKER.len());
    out.push_str(&value[..cut]);
    out.push_str(TRUNCATION_MARKER);
    out
}

/// Reads a required "(bounded)" text field: present and a JSON string, with
/// [`bounded_text`] applied. Missing or the wrong JSON type is malformed —
/// the same treatment `session_id`/`cwd` already get.
fn read_required_text(raw: &Value, key: &str) -> Result<String, DropReason> {
    match raw.get(key).and_then(Value::as_str) {
        Some(value) => Ok(bounded_text(value)),
        None => Err(DropReason::MalformedInput),
    }
}

/// Reads an optional "(bounded)" text field: absent/null is `None`; present
/// must be a JSON string (bounded), otherwise malformed — `denial_reason`
/// is the only field of this shape (`claude.md` R14).
fn read_optional_text(raw: &Value, key: &str) -> Result<Option<String>, DropReason> {
    match raw.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(value)) => Ok(Some(bounded_text(value))),
        Some(_) => Err(DropReason::MalformedInput),
    }
}

/// Reads the required `tool_input` field: the hook's own JSON object,
/// serialized to compact JSON text and then bounded (`claude.md` R14).
/// Never parsed back into structured data anywhere downstream.
fn read_tool_input(raw: &Value) -> Result<String, DropReason> {
    match raw.get("tool_input") {
        Some(value @ Value::Object(_)) => {
            let serialized = serde_json::to_string(value).expect("a JSON object always serializes");
            Ok(bounded_text(&serialized))
        }
        _ => Err(DropReason::MalformedInput),
    }
}

/// Reads the required `tool_response` field: a JSON string is bounded
/// directly; a JSON object (a real captured `PostToolUse` completion, e.g.
/// `AskUserQuestion`'s structured answer — `tasks/spikes/2026-09-08-
/// question-tool-events.md`) is serialized to compact JSON text first, then
/// bounded the same way `read_tool_input` handles an object (`claude.md`
/// R14: "bounded JSON value: object or string"). Never parsed back into
/// structured data anywhere downstream.
fn read_tool_response(raw: &Value) -> Result<String, DropReason> {
    match raw.get("tool_response") {
        Some(Value::String(value)) => Ok(bounded_text(value)),
        Some(value @ Value::Object(_)) => {
            let serialized = serde_json::to_string(value).expect("a JSON object always serializes");
            Ok(bounded_text(&serialized))
        }
        _ => Err(DropReason::MalformedInput),
    }
}

/// Reads the optional `transcript_path` "(path)" field (`claude.md`
/// R14/R15, added 2026-09-16): missing/null is `None`. Unlike every other
/// typed field in this module, a value of the wrong JSON type is *not*
/// malformed — R14's "(path)" rule is that only this field is ever lost,
/// never the whole event, and that covers a wrong type exactly the same as
/// an out-of-bounds or empty value: none of the three is a reason to drop
/// `SessionStart`/`SubagentStart`'s other fields. Over
/// [`MAX_TRANSCRIPT_PATH_LEN`] UTF-8 bytes or empty also drops only this
/// field. Never truncated: a truncated path names a different file, or none
/// at all, and the adapter must never open a value it cannot be sure is the
/// real one.
fn read_transcript_path(raw: &Value) -> Option<String> {
    match raw.get("transcript_path") {
        Some(Value::String(value))
            if !value.trim().is_empty() && value.len() <= MAX_TRANSCRIPT_PATH_LEN =>
        {
            Some(value.clone())
        }
        _ => None,
    }
}

/// A short opaque label is valid purely by length — these fields are
/// documented with "e.g." (open-ended), not a closed value set
/// (`claude.md` R14).
fn valid_label(value: &str) -> bool {
    value.len() <= MAX_LABEL_LEN
}

/// Reads a required short label. Missing or the wrong JSON type is
/// malformed; present but over `MAX_LABEL_LEN` drops the event as an
/// invalid label — distinct categories, matching how `session_id` separates
/// "missing" from "too long."
fn read_required_label(raw: &Value, key: &str) -> Result<String, DropReason> {
    match raw.get(key) {
        Some(Value::String(value)) if valid_label(value) => Ok(value.clone()),
        Some(Value::String(_)) => Err(DropReason::InvalidLabel),
        _ => Err(DropReason::MalformedInput),
    }
}

/// Reads an optional short label: absent/null is `None`; present must be a
/// string within `MAX_LABEL_LEN` or the whole event is dropped.
fn read_optional_label(raw: &Value, key: &str) -> Result<Option<String>, DropReason> {
    match raw.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(value)) if valid_label(value) => Ok(Some(value.clone())),
        Some(_) => Err(DropReason::InvalidLabel),
    }
}

fn parse_session_start(raw: &Value) -> Result<ClaudeEvent, DropReason> {
    let source = match raw.get("source") {
        None | Some(Value::Null) => None,
        Some(Value::String(value)) => match SessionStartSource::parse(value) {
            Some(source) => Some(source),
            None => return Err(DropReason::InvalidMetadata),
        },
        Some(_) => return Err(DropReason::InvalidMetadata),
    };
    let transcript_path = read_transcript_path(raw);
    Ok(ClaudeEvent::SessionStart {
        source,
        transcript_path,
    })
}

fn parse_user_prompt_submit(raw: &Value) -> Result<ClaudeEvent, DropReason> {
    let prompt = read_required_text(raw, "prompt")?;
    Ok(ClaudeEvent::UserPromptSubmit { prompt })
}

fn parse_pre_tool_use(raw: &Value) -> Result<ClaudeEvent, DropReason> {
    let tool_name = read_required_label(raw, "tool_name")?;
    let tool_use_id = read_required_label(raw, "tool_use_id")?;
    let tool_input = read_tool_input(raw)?;
    let prompt_id = read_optional_label(raw, "prompt_id")?;
    let agent_id = read_optional_label(raw, "agent_id")?;
    let agent_type = read_optional_label(raw, "agent_type")?;
    Ok(ClaudeEvent::PreToolUse {
        tool_name,
        tool_use_id,
        tool_input,
        prompt_id,
        agent_id,
        agent_type,
    })
}

fn parse_post_tool_use(raw: &Value) -> Result<ClaudeEvent, DropReason> {
    let tool_name = read_required_label(raw, "tool_name")?;
    let tool_use_id = read_required_label(raw, "tool_use_id")?;
    let tool_input = read_tool_input(raw)?;
    let tool_response = read_tool_response(raw)?;
    let prompt_id = read_optional_label(raw, "prompt_id")?;
    let agent_id = read_optional_label(raw, "agent_id")?;
    let agent_type = read_optional_label(raw, "agent_type")?;
    Ok(ClaudeEvent::PostToolUse {
        tool_name,
        tool_use_id,
        tool_input,
        tool_response,
        prompt_id,
        agent_id,
        agent_type,
    })
}

fn parse_post_tool_use_failure(raw: &Value) -> Result<ClaudeEvent, DropReason> {
    let tool_name = read_required_label(raw, "tool_name")?;
    let tool_use_id = read_required_label(raw, "tool_use_id")?;
    let tool_input = read_tool_input(raw)?;
    let error = read_required_text(raw, "error")?;
    let error_type = read_optional_label(raw, "error_type")?;
    let agent_id = read_optional_label(raw, "agent_id")?;
    let agent_type = read_optional_label(raw, "agent_type")?;
    Ok(ClaudeEvent::PostToolUseFailure {
        tool_name,
        tool_use_id,
        tool_input,
        error,
        error_type,
        agent_id,
        agent_type,
    })
}

fn parse_permission_request(raw: &Value) -> Result<ClaudeEvent, DropReason> {
    let tool_name = read_required_label(raw, "tool_name")?;
    // Spec R14: "optional tool_use_id (label when present)" — captured real
    // payloads omit it entirely (`tasks/spikes/2026-09-08-question-tool-
    // events.md`), unlike every other tool_use_id-bearing event.
    let tool_use_id = read_optional_label(raw, "tool_use_id")?;
    let tool_input = read_tool_input(raw)?;
    let prompt_id = read_optional_label(raw, "prompt_id")?;
    Ok(ClaudeEvent::PermissionRequest {
        tool_name,
        tool_use_id,
        tool_input,
        prompt_id,
    })
}

fn parse_permission_denied(raw: &Value) -> Result<ClaudeEvent, DropReason> {
    let tool_name = read_required_label(raw, "tool_name")?;
    let tool_use_id = read_required_label(raw, "tool_use_id")?;
    let denial_reason = read_optional_text(raw, "denial_reason")?;
    Ok(ClaudeEvent::PermissionDenied {
        tool_name,
        tool_use_id,
        denial_reason,
    })
}

fn parse_elicitation(raw: &Value) -> Result<ClaudeEvent, DropReason> {
    let tool_use_id = read_required_label(raw, "tool_use_id")?;
    let server_name = read_required_label(raw, "server_name")?;
    let elicitation_request = read_required_text(raw, "elicitation_request")?;
    Ok(ClaudeEvent::Elicitation {
        tool_use_id,
        server_name,
        elicitation_request,
    })
}

fn parse_elicitation_result(raw: &Value) -> Result<ClaudeEvent, DropReason> {
    let tool_use_id = read_required_label(raw, "tool_use_id")?;
    let server_name = read_required_label(raw, "server_name")?;
    let user_response = read_required_text(raw, "user_response")?;
    Ok(ClaudeEvent::ElicitationResult {
        tool_use_id,
        server_name,
        user_response,
    })
}

fn parse_notification(raw: &Value) -> Result<ClaudeEvent, DropReason> {
    let notification_type = read_optional_label(raw, "notification_type")?;
    // The real Claude payload names this field `message`, not
    // `notification_message` (`tasks/spikes/2026-09-08-question-tool-
    // events.md`); `notification_message` is this record's own wire name.
    let notification_message = read_required_text(raw, "message")?;
    let prompt_id = read_optional_label(raw, "prompt_id")?;
    Ok(ClaudeEvent::Notification {
        notification_type,
        notification_message,
        prompt_id,
    })
}

fn parse_stop(raw: &Value) -> Result<ClaudeEvent, DropReason> {
    let last_assistant_message = read_required_text(raw, "last_assistant_message")?;
    let agent_id = read_optional_label(raw, "agent_id")?;
    let agent_type = read_optional_label(raw, "agent_type")?;
    Ok(ClaudeEvent::Stop {
        last_assistant_message,
        agent_id,
        agent_type,
    })
}

fn parse_stop_failure(raw: &Value) -> Result<ClaudeEvent, DropReason> {
    let error_type = read_optional_label(raw, "error_type")?;
    Ok(ClaudeEvent::StopFailure { error_type })
}

fn parse_subagent_start(raw: &Value) -> Result<ClaudeEvent, DropReason> {
    let agent_id = read_required_label(raw, "agent_id")?;
    let agent_type = read_optional_label(raw, "agent_type")?;
    let agent_prompt = read_optional_text(raw, "agent_prompt")?;
    let transcript_path = read_transcript_path(raw);
    Ok(ClaudeEvent::SubagentStart {
        agent_id,
        agent_type,
        agent_prompt,
        transcript_path,
    })
}

fn parse_subagent_stop(raw: &Value) -> Result<ClaudeEvent, DropReason> {
    let agent_id = read_required_label(raw, "agent_id")?;
    let agent_type = read_optional_label(raw, "agent_type")?;
    let last_assistant_message = read_required_text(raw, "last_assistant_message")?;
    let stop_reason = read_optional_label(raw, "stop_reason")?;
    Ok(ClaudeEvent::SubagentStop {
        agent_id,
        agent_type,
        last_assistant_message,
        stop_reason,
    })
}

fn parse_session_end(raw: &Value) -> Result<ClaudeEvent, DropReason> {
    let reason = match raw.get("reason") {
        None | Some(Value::Null) => None,
        Some(Value::String(value)) => match SessionEndReason::parse(value) {
            Some(reason) => Some(reason),
            None => return Err(DropReason::InvalidMetadata),
        },
        Some(_) => return Err(DropReason::InvalidMetadata),
    };
    Ok(ClaudeEvent::SessionEnd { reason })
}

fn valid_session_id(value: &str) -> bool {
    !value.trim().is_empty() && value.len() <= MAX_SESSION_ID_LEN
}

fn valid_cwd(value: &str) -> bool {
    !value.trim().is_empty() && value.len() <= MAX_CWD_LEN
}

fn dropped(reason: DropReason) -> ParseOutcome {
    report_drop(reason);
    ParseOutcome::Dropped(reason)
}

/// How a delivery attempt ended. Every variant is a success for Claude
/// (`claude.md` R16): the helper must never fail, block, or delay Claude.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeliveryOutcome {
    /// The envelope was written to the listener.
    Sent,
    /// No listener socket is reachable at all: the path is missing, or the
    /// path exists but is not a Unix socket.
    ListenerAbsent,
    /// A Unix socket exists at the path but the listener behind it did not
    /// accept the delivery within the bounded time or refused the
    /// connection: a busy/full accept queue, a restarting listener, a stale
    /// leftover socket file, or a permission problem. On some platforms a
    /// full queue blocks the connect until the deadline; on others it is
    /// refused instantly — both are the same consumer-visible case: the
    /// listener is not reachable right now.
    ListenerUnavailable,
    /// The complete escaped envelope exceeds the wire bound before any socket
    /// metadata, connection, or write is attempted.
    EnvelopeTooLarge,
}

impl DeliveryOutcome {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Sent => "sent",
            Self::ListenerAbsent => "listener absent",
            Self::ListenerUnavailable => "listener unavailable",
            Self::EnvelopeTooLarge => "envelope too large",
        }
    }
}

/// Deliver one record to the default user-scoped socket (see
/// [`claude_socket_path`]). When no user-scoped location can be
/// established at all, reports the harmless unavailable drop outcome —
/// there is deliberately no shared, system-wide fallback
/// (`claude.md` R15/R16).
pub async fn deliver(record: &ClaudeHookRecord) -> DeliveryOutcome {
    // The one deadline starts before socket-path resolution, so the whole
    // helper attempt — resolution, metadata, connect, write — fits it.
    let deadline = tokio::time::Instant::now() + DELIVERY_TIMEOUT;
    match claude_socket_path() {
        Some(path) => deliver_before(record, &path, deadline).await,
        None => {
            let outcome = DeliveryOutcome::ListenerUnavailable;
            report_delivery(outcome);
            outcome
        }
    }
}

/// Deliver one record to an explicit socket path. Best-effort and bounded:
/// missing/stale/busy listeners are reported, never errors, and the whole
/// attempt fits the single [`DELIVERY_TIMEOUT`] budget — including
/// filesystem metadata work such as `symlink_metadata`, not only
/// connect/write (`claude.md` R16).
pub async fn deliver_to(record: &ClaudeHookRecord, socket_path: &Path) -> DeliveryOutcome {
    let deadline = tokio::time::Instant::now() + DELIVERY_TIMEOUT;
    deliver_before(record, socket_path, deadline).await
}

/// Shared delivery core: serialization, metadata, connect, and write all
/// run inside the single deadline. Any part overrunning the remaining
/// budget yields the harmless `ListenerUnavailable` outcome.
async fn deliver_before(
    record: &ClaudeHookRecord,
    socket_path: &Path,
    deadline: tokio::time::Instant,
) -> DeliveryOutcome {
    let attempt = async {
        let wire = match serialize_envelope(record) {
            Ok(wire) => wire,
            Err(EnvelopeSerializeError::Oversized) => return DeliveryOutcome::EnvelopeTooLarge,
        };
        match tokio::fs::symlink_metadata(socket_path).await {
            Ok(metadata) if metadata.file_type().is_socket() => {
                match UnixStream::connect(socket_path).await {
                    Ok(mut stream) => match stream.write_all(wire.as_bytes()).await {
                        Ok(()) => DeliveryOutcome::Sent,
                        Err(_) => DeliveryOutcome::ListenerUnavailable,
                    },
                    Err(error) => connect_error_outcome(&error),
                }
            }
            Ok(_) => DeliveryOutcome::ListenerAbsent,
            Err(error) if error.kind() == ErrorKind::NotFound => DeliveryOutcome::ListenerAbsent,
            Err(_) => DeliveryOutcome::ListenerUnavailable,
        }
    };
    let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
    let outcome = match timeout(remaining, attempt).await {
        Ok(outcome) => outcome,
        Err(_) => DeliveryOutcome::ListenerUnavailable,
    };
    report_delivery(outcome);
    outcome
}

fn connect_error_outcome(error: &std::io::Error) -> DeliveryOutcome {
    match error.kind() {
        // The path vanished between the metadata check and the connect —
        // there is truly no listener socket anymore (R16).
        ErrorKind::NotFound => DeliveryOutcome::ListenerAbsent,
        // A socket file exists, but the listener behind it is not accepting:
        // a busy/full queue, a restarting listener, or a stale leftover
        // socket file. Stale and busy cannot be told apart at connect time
        // (macOS, for instance, refuses a full queue instantly with
        // `ECONNREFUSED`), so both report the same harmless "unreachable
        // now" outcome (R16); only a missing/non-socket path is Absent.
        _ => DeliveryOutcome::ListenerUnavailable,
    }
}

/// The user-scoped socket path for this user (`claude.md` R15), resolved in
/// precedence order. Returns `None` when no user-scoped location can be
/// established — the caller then reports the harmless unavailable/drop
/// outcome. There is deliberately no shared, system-wide fallback and no
/// widening of permissions to create one:
/// 1. `DASHBOARD_CLAUDE_SOCKET` environment variable (explicit override).
/// 2. `$XDG_RUNTIME_DIR/dashboard-claude.sock` (per-user runtime dir).
/// 3. `$HOME/.local/state/dashboard/claude.sock` (per-user home state).
pub fn claude_socket_path() -> Option<PathBuf> {
    if let Some(path) = env::var_os(SOCKET_ENV_VAR) {
        let path = PathBuf::from(path);
        if !path.as_os_str().is_empty() {
            return Some(path);
        }
    }
    if let Some(runtime_dir) = env::var_os("XDG_RUNTIME_DIR") {
        let dir = PathBuf::from(runtime_dir);
        if !dir.as_os_str().is_empty() {
            return Some(dir.join("dashboard-claude.sock"));
        }
    }
    if let Some(home) = env::var_os("HOME") {
        let path = PathBuf::from(home).join(".local/state/dashboard/claude.sock");
        if !path.as_os_str().is_empty() {
            return Some(path);
        }
    }
    None
}

/// Category-only drop log line (R14: rejected values never appear in logs).
fn report_drop(reason: DropReason) {
    log_line(&format!(
        "agentgrid claude-hook: dropped ({})",
        reason.as_str()
    ));
}

/// Category-only delivery log line; non-`Sent` outcomes are expected daily
/// operation (dashboard not running), so they are informational, never
/// errors.
fn report_delivery(outcome: DeliveryOutcome) {
    if outcome != DeliveryOutcome::Sent {
        log_line(&format!(
            "agentgrid claude-hook: delivery unavailable ({})",
            outcome.as_str()
        ));
    }
}

/// Single logging sink for the module. In production this is stderr and
/// lines carry only a category, never payload values (R14). The
/// `#[cfg(test)]` capture target lets the Cargo integration tests (which
/// compile this module via `#[path]`) assert that privacy property against
/// the actual log stream.
fn log_line(line: &str) {
    #[cfg(test)]
    {
        use std::io::Write;
        if let Ok(mut capture) = test_log::CAPTURE.lock() {
            if let Some(buffer) = capture.as_mut() {
                let _ = writeln!(buffer, "{line}");
                return;
            }
        }
    }
    eprintln!("{line}");
}

/// Test-only logging seam: while a test holds `Some(buffer)` in `CAPTURE`,
/// category-only lines are written there instead of stderr. Never used by
/// production code.
#[cfg(test)]
pub mod test_log {
    use std::sync::Mutex;

    /// `Some(buffer)` while a test is capturing; `None` means stderr.
    pub static CAPTURE: Mutex<Option<Vec<u8>>> = Mutex::new(None);
}

#[cfg(test)]
#[path = "hook_tests.rs"]
mod tests;
