//! HTTP client for the opencode2 REST API (SPEC.md §1). One method per
//! endpoint we use, plus the data shapes needed to interpret responses.
//! This module owns all knowledge of opencode's JSON wire format AND how
//! to obtain/refresh credentials for it (SPEC.md §7.10) — callers
//! (tools.rs, sse.rs) never parse opencode responses or touch `pair`.

use crate::error::Result;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::time::Duration;
use tokio::sync::RwLock;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelRef {
    pub id: String,
    #[serde(rename = "providerID")]
    pub provider_id: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SessionTime {
    pub created: i64,
    pub updated: i64,
    #[serde(default)]
    pub idle: Option<i64>,
}

/// `location` on a session response (SPEC §1). Only `directory` is modeled —
/// it's the one field the dashboard's project-identity resolver reads
/// (`client.md` R1.6); nothing else on this object is used anywhere yet.
#[derive(Debug, Clone, Deserialize)]
pub struct SessionLocation {
    pub directory: String,
}

/// `tokens.cache` on a session response — prompt-cache read/write counts.
/// `#[serde(default)]` per sub-field: verified live (`GET /api/session`,
/// opencode2 v0.0.0-beta-19234) as always `{"read","write"}` on every
/// session observed, but this shape is not documented anywhere upstream,
/// only observed, so a provider that omits one half degrades to `0` rather
/// than failing the whole deserialize.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct TokensCache {
    #[serde(default)]
    pub read: u64,
    #[serde(default)]
    pub write: u64,
}

/// `tokens` on a session response (`tasks/2026-09-16-session-metadata/
/// design.md` P3 — previously an untyped `Value`). Verified live against a
/// real opencode2 server: every session in `GET /api/session` carries
/// `{"input","output","reasoning","cache":{"read","write"}}`, reasoning-heavy
/// sessions included (one observed session: `reasoning: 165216`, larger than
/// `input`+`output` combined) — `reasoning` is a real, sometimes-dominant
/// count, which is why the dashboard's shared `Usage` type
/// (`dashboard::snapshot::Usage`) carries its own `reasoning_tokens` field
/// rather than folding it into `output`. `#[serde(default)]` per field: this
/// shape is not documented anywhere upstream, only observed, so a provider
/// that omits a field degrades to `0` rather than failing the whole
/// deserialize.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct Tokens {
    #[serde(default)]
    pub input: u64,
    #[serde(default)]
    pub output: u64,
    #[serde(default)]
    pub reasoning: u64,
    #[serde(default)]
    pub cache: TokensCache,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SessionInfo {
    pub id: String,
    #[serde(default)]
    pub outcome: Option<String>,
    pub time: SessionTime,
    pub cost: f64,
    #[serde(default)]
    pub tokens: Tokens,
    #[serde(default)]
    pub title: Option<String>,
    /// The model currently (or most recently) running this session.
    /// Verified live alongside `tokens` above: every session in `GET
    /// /api/session` carries `{"id","providerID","variant"}` — `variant` is
    /// not modeled on `ModelRef` (unused elsewhere), which is harmless since
    /// this struct has no `deny_unknown_fields`.
    #[serde(default)]
    pub model: Option<ModelRef>,
    // --- Additive fields below, added for the dashboard adapter (T09).
    // opencode sends all four on every session response; the bridge simply
    // never had a reason to read them before. `#[serde(default)]` on each
    // means a session response missing any of them (or the bridge's own
    // test fixtures, which don't set them) still deserializes exactly as
    // before — this is a pure addition, not a reshape (see
    // `docs/specs/dashboard/client.md`, "Known implementation gap").
    /// The session's working directory. Source for the dashboard's project
    /// identity resolution (`client.md` R1.6) — never `projectID` below,
    /// which collides every non-git directory into opencode's own
    /// `"global"` bucket (confirmed by the T01 spike,
    /// `tmp/2026-09-02-project-identity-spike/EVIDENCE.md`).
    #[serde(default)]
    pub location: Option<SessionLocation>,
    /// opencode's own internal project id (a 40-char hex hash per git repo,
    /// or the literal string `"global"` for any non-git directory). Kept
    /// for completeness/future adapters; the dashboard's project identity
    /// deliberately does not read this field — see `location` above.
    #[serde(default, rename = "projectID")]
    pub project_id: Option<String>,
    /// Project-relative path of `location.directory`, when opencode
    /// computes one. Not used by project-identity resolution (which reads
    /// `location.directory` directly); kept for parity with the wire shape.
    #[serde(default)]
    pub subpath: Option<String>,
    /// Set when this session is a subagent delegation: the parent session's
    /// native id. Not part of the "Extending SessionInfo" list in the T09
    /// contract (which named only `location`/`projectID`/`subpath`), but
    /// required by the same contract's session-snapshot shape ("parentID —
    /// subagent sessions point at their parent") and confirmed on the wire
    /// by the T01 spike's check 3. Added here for the same reason and under
    /// the same additive-only rule as the other three fields.
    #[serde(default, rename = "parentID")]
    pub parent_id: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct MessageTime {
    pub created: i64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct MessagePart {
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub text: Option<String>,
}

/// The error opencode attaches to an assistant message when its turn fails
/// before/while producing output — e.g. a provider `402` credit rejection,
/// which emits `session.execution.failed` with `data.error={type,message,
/// status}` and persists that same shape as a top-level `error` on the
/// assistant message (verified live against `GET /session/{id}/message`).
/// Captured so the bridge can hand the real reason back to the caller
/// instead of an empty output.
#[derive(Debug, Clone, Deserialize)]
pub struct MessageError {
    #[serde(rename = "type")]
    pub kind: String,
    pub message: String,
    #[serde(default)]
    pub status: Option<i64>,
}

impl MessageError {
    /// One-line, human-readable rendering for a tool reply / CC callback,
    /// e.g. `provider.unknown (402): This request requires more credits…`.
    pub fn display(&self) -> String {
        match self.status {
            Some(status) => format!("{} ({}): {}", self.kind, status, self.message),
            None => format!("{}: {}", self.kind, self.message),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct Message {
    #[serde(rename = "type")]
    pub kind: String, // "user" | "assistant"
    pub time: MessageTime,
    #[serde(default)]
    pub content: Vec<MessagePart>, // present on assistant messages only
    #[serde(default)]
    pub error: Option<MessageError>, // set when this turn failed (assistant only)
    /// Set on an assistant message once its turn has gone terminal (e.g.
    /// `"stop"`) — absent while the turn is still streaming, and always
    /// absent on a user message. T10 evidence (`GET /session/{id}/message`,
    /// live against opencode2 `beta-17823`): this is the one field that
    /// reliably distinguishes "finished" from "still running" on a server
    /// where `SessionInfo::outcome`/`time.idle` never populate at all.
    #[serde(default)]
    pub finish: Option<String>,
}

/// Both halves of a finished turn: the assistant's output `text` (None if
/// the turn produced none) and, if it failed, the `error` reason. A failed
/// turn typically has `text: None, error: Some(..)`; a normal turn has
/// `text: Some(..), error: None`. Both are read from a single `GET
/// /message` so the "how we read opencode's message shape" logic stays in
/// one place (SPEC.md §7).
#[derive(Debug, Clone, Default)]
pub struct FinalTurn {
    pub text: Option<String>,
    pub error: Option<String>,
}

/// `source` on a permission gate (`GET /session/{id}/permission`, verified
/// live against a real opencode2 server): `type` is a discriminant (`"tool"`
/// observed; other variants may exist and are not modeled — callers must not
/// assume `"tool"` is the only one). `id` is the correlated tool call id when
/// `type == "tool"`.
#[derive(Debug, Clone, Deserialize)]
pub struct PermissionSource {
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub id: Option<String>,
}

/// One pending permission gate, as returned by `GET
/// /session/{id}/permission` (verified live: `{"data": [{"id", "sessionID",
/// "action", "resources", "save", "source"}, ...]}`). Only the fields the
/// dashboard's `PermissionLane` correlation rule needs are modeled; `action`/
/// `resources`/`save` are present on the wire but unused today.
#[derive(Debug, Clone, Deserialize)]
pub struct PermissionRequest {
    pub id: String,
    #[serde(default)]
    pub source: Option<PermissionSource>,
}

/// [`Client::get_permissions`]'s typed failure — distinguishes an
/// authoritative 404 (`SessionGone`) from every other transport/response
/// failure, mirroring the three-way outcome
/// `tasks/2026-09-09-opencode-permission-detection.design.md` §7 requires
/// (`Current`/`SessionGone`/`TransportFailed`; `Current` is `Ok` here).
#[derive(Debug)]
pub enum GetPermissionsError {
    SessionGone,
    Transport(Box<dyn std::error::Error + Send + Sync>),
}

#[derive(Debug, Clone, Deserialize)]
pub struct ModelInfo {
    pub id: String,
    #[serde(rename = "providerID")]
    pub provider_id: String,
    pub name: String,
    #[serde(default)]
    pub enabled: bool,
}

/// Default per-request HTTP timeout for everything except `/wait` (which is
/// governed by the application-level `WAIT_CAP` in `tools.rs`). A half-open
/// TCP connection or an unresponsive opencode would otherwise stall ordinary
/// calls indefinitely — including the periodic sweep, which iterates
/// tracked sessions serially (SPEC §7.3). 30s is well above any reasonable
/// p99 for an in-process server.
const DEFAULT_REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

/// The model an agent is pinned to (`GET /api/agent` → `.model`). Null for
/// built-in agents (Build/Explore/etc.) that inherit the session's default
/// model instead of pinning one.
#[derive(Debug, Clone, Deserialize)]
pub struct AgentModel {
    pub id: String,
    #[serde(rename = "providerID")]
    pub provider_id: String,
}

/// One opencode agent from `GET /api/agent` (SPEC.md §5). The name is the
/// handle callers pass as `opencode_task`'s `agent`.
#[derive(Debug, Clone, Deserialize)]
pub struct AgentInfo {
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub hidden: bool,
    #[serde(default)]
    pub model: Option<AgentModel>,
}

/// Final output text of the most recent assistant message: the concat of
/// `text` parts, ignoring `reasoning` parts (SPEC.md §1). `GET /message`
/// returns messages newest-first (observed live), but we don't rely on
/// that ordering — we pick the assistant message with the latest
/// `time.created` explicitly.
pub fn latest_assistant_text(messages: &[Message]) -> Option<String> {
    messages
        .iter()
        .filter(|m| m.kind == "assistant")
        .max_by_key(|m| m.time.created)
        .map(|m| {
            m.content
                .iter()
                .filter(|p| p.kind == "text")
                .filter_map(|p| p.text.as_deref())
                .collect::<Vec<_>>()
                .join("")
        })
}

/// The failure reason on the latest assistant turn, if it carries one.
/// Read from the same "latest assistant message" as `latest_assistant_text`
/// so text and error describe the same turn. `None` for a turn that didn't
/// fail (the normal case).
pub fn latest_assistant_error(messages: &[Message]) -> Option<String> {
    messages
        .iter()
        .filter(|m| m.kind == "assistant")
        .max_by_key(|m| m.time.created)
        .and_then(|m| m.error.as_ref())
        .map(MessageError::display)
}

/// What a session's newest message establishes about its turn, as the wire
/// itself states it. A pure reading of the harness's own record — no policy,
/// no default, and deliberately not a boolean: the `false` of a
/// "not finished?" predicate used to conflate four different wire facts, and
/// callers read all four as "still running" (T19 v3,
/// `tasks/2026-09-19-invariant-rebuild-completion/contracts/
/// T19-opencode-heartbeat-removal.md` Rule 1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LatestTurnEvidence {
    /// The newest message is an assistant message the wire has not marked
    /// terminal (`finish` and `error` both absent): the wire says assistant
    /// work is outstanding on it. This is the only reading in which the wire
    /// itself attests an open turn.
    UnfinishedAssistant,
    /// The newest message is an assistant message the wire marks terminal
    /// (`finish` present, or an error without `finish` — see
    /// [`MessageError`]'s doc comment).
    FinishedAssistant,
    /// The newest message is not assistant work at all: a `user` message whose
    /// request is outstanding, or any other non-assistant kind the wire
    /// carries (a `compaction` marker was observed live on `beta-17823`). None
    /// of them says anything about whether a turn is running — an
    /// answered-later request, an abandoned one, and a bookkeeping marker look
    /// identical here.
    NonAssistantMessage,
    /// The session's history carries no messages at all (or the read returned
    /// none). Nothing is claimed either way.
    Absent,
}

/// The newest message (by `time.created`, not list position — the same
/// defensive stance as [`latest_assistant_text`]) classified as evidence about
/// the session's current turn. `messages` may be the full history or just the
/// newest entry (the cheap `limit=1` probe), since only the max-`time.created`
/// entry is read.
pub fn latest_turn_evidence(messages: &[Message]) -> LatestTurnEvidence {
    match messages.iter().max_by_key(|m| m.time.created) {
        None => LatestTurnEvidence::Absent,
        Some(message) if message.kind == "assistant" => {
            if message.finish.is_some() || message.error.is_some() {
                LatestTurnEvidence::FinishedAssistant
            } else {
                LatestTurnEvidence::UnfinishedAssistant
            }
        }
        Some(_) => LatestTurnEvidence::NonAssistantMessage,
    }
}

/// Connection info for the paired opencode2 server. Swappable at runtime
/// (SPEC.md §7.10: a server restart rotates the port and password).
#[derive(Debug, Clone)]
pub struct Creds {
    pub base_url: String, // e.g. "http://127.0.0.1:PORT/api"
    pub username: String,
    pub password: String,
}

/// Resolves the opencode2 binary path: `OPENCODE2_BIN` env override, else
/// `~/.opencode/bin/opencode2` (SPEC.md §1).
pub fn resolve_bin() -> String {
    std::env::var("OPENCODE2_BIN").unwrap_or_else(|_| {
        let home =
            std::env::var("HOME").expect("HOME must be set to locate the default opencode2 binary");
        format!("{home}/.opencode/bin/opencode2")
    })
}

/// Runs `<bin> pair` and parses its "URLs / Username / Password" lines
/// (SPEC.md §1). Called at startup, and again by `Client::repair` after a
/// connect failure or 401 (SPEC.md §7.10).
pub async fn pair(bin: &str) -> Result<Creds> {
    let output = tokio::process::Command::new(bin)
        .arg("pair")
        .output()
        .await
        .map_err(|e| format!("failed to run `{bin} pair`: {e}"))?;

    if !output.status.success() {
        return Err(format!(
            "`{bin} pair` exited with {}: {}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        )
        .into());
    }

    let text = String::from_utf8_lossy(&output.stdout);
    let url = extract_field(&text, "URLs").ok_or("`opencode2 pair` output missing URLs line")?;
    let username =
        extract_field(&text, "Username").ok_or("`opencode2 pair` output missing Username line")?;
    let password =
        extract_field(&text, "Password").ok_or("`opencode2 pair` output missing Password line")?;

    Ok(Creds {
        base_url: format!("{url}/api"),
        username,
        password,
    })
}

fn extract_field(text: &str, label: &str) -> Option<String> {
    text.lines().find_map(|line| {
        line.trim()
            .strip_prefix(label)
            .map(|rest| rest.trim().to_string())
    })
}

/// Distinguishes a failure worth retrying-after-repair (connection
/// refused, or a 401 that means our creds went stale) from every other
/// failure, which is a normal boundary error (SPEC.md §7.10).
enum SendError {
    Retryable(String),
    Fatal(Box<dyn std::error::Error + Send + Sync>),
}

impl From<String> for SendError {
    fn from(s: String) -> Self {
        SendError::Fatal(s.into())
    }
}

pub struct Client {
    http: reqwest::Client,
    creds: RwLock<Creds>,
    opencode2_bin: String,
}

impl Client {
    pub fn new(opencode2_bin: String, creds: Creds) -> Self {
        // Default request timeout = DEFAULT_REQUEST_TIMEOUT. `/wait` overrides
        // this on a per-request basis (it must, since the whole point of
        // `/wait` is to block until the turn goes idle).
        let http = reqwest::Client::builder()
            .timeout(DEFAULT_REQUEST_TIMEOUT)
            .build()
            .expect("reqwest client builder with static config should not fail");
        Self {
            http,
            creds: RwLock::new(creds),
            opencode2_bin,
        }
    }

    /// Re-runs `pair` and swaps in the fresh URL/creds. Called once,
    /// automatically, when a request hits a connect error or 401
    /// (SPEC.md §7.10 — opencode2 restarting rotates its port and password).
    async fn repair(&self) -> Result<()> {
        let fresh = pair(&self.opencode2_bin).await?;
        let mut creds = self.creds.write().await;
        eprintln!(
            "[bridge] opencode: re-paired ({} -> {})",
            creds.base_url, fresh.base_url
        );
        *creds = fresh;
        Ok(())
    }

    /// Sends one request and classifies the outcome: success, retryable
    /// (connect error / 401), or fatal. Doesn't hold the creds lock across
    /// the network await. `timeout` overrides the client's default
    /// per-request timeout — `Some(DEFAULT_REQUEST_TIMEOUT)` for ordinary
    /// calls, `Some(Duration::from_secs(300))` for `/wait`, and `None`
    /// for the long-lived SSE stream (`/event`), which must stay open
    /// indefinitely. Per-read idle timeouts live in `sse.rs` for the
    /// SSE case; the HTTP layer doesn't impose one.
    async fn send_raw(
        &self,
        method: reqwest::Method,
        path: &str,
        body: Option<&Value>,
        timeout: Option<Duration>,
    ) -> std::result::Result<reqwest::Response, SendError> {
        let (url, username, password) = {
            let creds = self.creds.read().await;
            (
                format!("{}{}", creds.base_url, path),
                creds.username.clone(),
                creds.password.clone(),
            )
        };
        let mut req = self
            .http
            .request(method, url)
            .basic_auth(&username, Some(&password));
        if let Some(t) = timeout {
            req = req.timeout(t);
        }
        if let Some(b) = body {
            req = req.json(b);
        }
        let resp = req.send().await.map_err(|e| {
            if e.is_connect() {
                SendError::Retryable(format!("connection error: {e}"))
            } else {
                SendError::Fatal(format!("{path}: request failed: {e}").into())
            }
        })?;
        if resp.status() == reqwest::StatusCode::UNAUTHORIZED {
            return Err(SendError::Retryable("401 Unauthorized".to_string()));
        }
        Ok(resp)
    }

    async fn send_once(
        &self,
        method: reqwest::Method,
        path: &str,
        body: Option<&Value>,
        timeout: Option<Duration>,
    ) -> std::result::Result<Value, SendError> {
        let resp = self.send_raw(method, path, body, timeout).await?;
        let status = resp.status();
        let text = resp.text().await.map_err(|e| {
            SendError::Fatal(format!("{path}: failed reading response body: {e}").into())
        })?;
        if !status.is_success() {
            return Err(SendError::Fatal(
                format!("{path} -> {status}: {text}").into(),
            ));
        }
        if text.is_empty() {
            return Ok(Value::Null);
        }
        serde_json::from_str(&text).map_err(|e| {
            SendError::Fatal(format!("{path}: invalid JSON response ({e}): {text}").into())
        })
    }

    /// Sends one HTTP request, basic-authed, and returns the parsed JSON
    /// body (or `Value::Null` for an empty body, e.g. 204 No Content).
    /// On a connect failure or 401, re-pairs once and retries the whole
    /// request before giving up (SPEC.md §7.10).
    async fn request(
        &self,
        method: reqwest::Method,
        path: &str,
        body: Option<Value>,
    ) -> Result<Value> {
        self.request_with_timeout(method, path, body, Some(DEFAULT_REQUEST_TIMEOUT))
            .await
    }

    /// Same as `request` but with a per-call timeout. `None` = no
    /// HTTP-layer timeout (used by `/event`); `Some(d)` = cap at `d`
    /// (used by `/wait`).
    async fn request_with_timeout(
        &self,
        method: reqwest::Method,
        path: &str,
        body: Option<Value>,
        timeout: Option<Duration>,
    ) -> Result<Value> {
        match self
            .send_once(method.clone(), path, body.as_ref(), timeout)
            .await
        {
            Ok(v) => Ok(v),
            Err(SendError::Fatal(e)) => Err(e),
            Err(SendError::Retryable(reason)) => {
                eprintln!("[bridge] opencode: {reason} on {path} — re-pairing once and retrying");
                self.repair()
                    .await
                    .map_err(|e| format!("re-pair after {reason} failed: {e}"))?;
                self.send_once(method, path, body.as_ref(), timeout)
                    .await
                    .map_err(|e| match e {
                        SendError::Fatal(e) => e,
                    SendError::Retryable(reason2) => format!(
                        "opencode server unreachable — re-pair ({path} still {reason2} after re-pairing)"
                    )
                    .into(),
                })
            }
        }
    }

    fn data_field(path: &str, value: Value) -> Result<Value> {
        match value {
            Value::Object(mut obj) => obj
                .remove("data")
                .ok_or_else(|| format!("{path}: response missing \"data\" field").into()),
            other => Err(format!("{path}: expected a JSON object response, got {other}").into()),
        }
    }

    pub async fn health(&self) -> Result<()> {
        self.request(reqwest::Method::GET, "/health", None).await?;
        Ok(())
    }

    pub async fn create_session(
        &self,
        model: Option<&ModelRef>,
        agent: Option<&str>,
        title: Option<&str>,
        directory: Option<&str>,
    ) -> Result<String> {
        let mut body = serde_json::Map::new();
        if let Some(m) = model {
            body.insert("model".into(), serde_json::to_value(m)?);
        }
        if let Some(a) = agent {
            body.insert("agent".into(), json!(a));
        }
        if let Some(t) = title {
            body.insert("title".into(), json!(t));
        }
        // `location.directory` sets the working directory the agent's tools
        // (edit/read/bash) operate in. Verified live: set → session runs
        // there; omitted → opencode defaults it to the SERVER's cwd
        // ($HOME), not the caller's project. So callers that want the agent
        // to touch a specific repo must pass this (SPEC.md §5).
        if let Some(d) = directory {
            body.insert("location".into(), json!({"directory": d}));
        }
        let resp = self
            .request(reqwest::Method::POST, "/session", Some(Value::Object(body)))
            .await?;
        let data = Self::data_field("/session", resp)?;
        let id = data
            .get("id")
            .and_then(Value::as_str)
            .ok_or("/session: response data missing \"id\"")?;
        Ok(id.to_string())
    }

    /// `origin` is stamped into `metadata.origin` on every prompt (SPEC.md
    /// §8 Layer 2): a durable provenance tag that survives the title being
    /// edited in the TUI. It is NEVER used to decide whether to notify —
    /// see the invariant documented on `registry::Registry::claim_notification`.
    pub async fn prompt(
        &self,
        session_id: &str,
        text: &str,
        delivery: Option<&str>,
        origin: &str,
    ) -> Result<()> {
        let mut body = serde_json::Map::new();
        body.insert("text".into(), json!(text));
        if let Some(d) = delivery {
            body.insert("delivery".into(), json!(d));
        }
        body.insert(
            "metadata".into(),
            json!({"origin": format!("cc-bridge:{origin}"), "bridge": true}),
        );
        self.request(
            reqwest::Method::POST,
            &format!("/session/{session_id}/prompt"),
            Some(Value::Object(body)),
        )
        .await?;
        Ok(())
    }

    pub async fn wait(&self, session_id: &str) -> Result<()> {
        // /wait must block until the turn goes idle — its purpose is to
        // outlast the turn. Override the client's default 30s timeout with
        // a longer per-request one (a few minutes) so the HTTP layer doesn't
        // kill the call before the application-level WAIT_CAP kicks in.
        // (tools.rs races /wait against tokio::time::timeout(WAIT_CAP, ...);
        // see tools::wait_and_finish.)
        self.request_with_timeout(
            reqwest::Method::POST,
            &format!("/session/{session_id}/wait"),
            None,
            Some(Duration::from_secs(300)),
        )
        .await?;
        Ok(())
    }

    pub async fn interrupt(&self, session_id: &str) -> Result<()> {
        self.request(
            reqwest::Method::POST,
            &format!("/session/{session_id}/interrupt"),
            None,
        )
        .await?;
        Ok(())
    }

    pub async fn get_session(&self, session_id: &str) -> Result<SessionInfo> {
        let path = format!("/session/{session_id}");
        let resp = self.request(reqwest::Method::GET, &path, None).await?;
        let data = Self::data_field(&path, resp)?;
        Ok(serde_json::from_value(data)?)
    }

    /// `GET /session/{id}/permission` — opencode's authoritative list of a
    /// session's currently-pending permission gates. Verified live, directly
    /// against this endpoint (isolated scratch `opencode2 serve` instance,
    /// `OPENCODE_DB` pointed at a scratch file, never the shared service):
    /// a real, gate-free session returns 200 with `{"data": []}`; a
    /// fabricated never-created session id and a real session deleted after
    /// creation both return 404 with `{"_tag":"SessionNotFoundError",...}`.
    /// No case producing a 404 for a session that still exists was found.
    /// Bypasses
    /// `request()`'s generic status handling (unlike every other call in
    /// this file) because the caller must distinguish that 404
    /// (`SessionGone`, authoritative) from every other failure
    /// (`Transport`) — collapsing them the way `request()` does for every
    /// other endpoint would lose exactly the distinction this call exists
    /// for.
    pub async fn get_permissions(
        &self,
        session_id: &str,
    ) -> std::result::Result<Vec<PermissionRequest>, GetPermissionsError> {
        let path = format!("/session/{session_id}/permission");
        match self
            .send_raw(
                reqwest::Method::GET,
                &path,
                None,
                Some(DEFAULT_REQUEST_TIMEOUT),
            )
            .await
        {
            Ok(resp) => Self::finish_get_permissions(&path, resp).await,
            Err(SendError::Fatal(e)) => Err(GetPermissionsError::Transport(e)),
            Err(SendError::Retryable(reason)) => {
                eprintln!("[bridge] opencode: {reason} on {path} — re-pairing once and retrying");
                if let Err(e) = self.repair().await {
                    return Err(GetPermissionsError::Transport(
                        format!("re-pair after {reason} failed: {e}").into(),
                    ));
                }
                match self
                    .send_raw(
                        reqwest::Method::GET,
                        &path,
                        None,
                        Some(DEFAULT_REQUEST_TIMEOUT),
                    )
                    .await
                {
                    Ok(resp) => Self::finish_get_permissions(&path, resp).await,
                    Err(SendError::Fatal(e)) => Err(GetPermissionsError::Transport(e)),
                    Err(SendError::Retryable(reason2)) => Err(GetPermissionsError::Transport(
                        format!(
                            "opencode server unreachable — re-pair ({path} still {reason2} after re-pairing)"
                        )
                        .into(),
                    )),
                }
            }
        }
    }

    async fn finish_get_permissions(
        path: &str,
        resp: reqwest::Response,
    ) -> std::result::Result<Vec<PermissionRequest>, GetPermissionsError> {
        if resp.status() == reqwest::StatusCode::NOT_FOUND {
            return Err(GetPermissionsError::SessionGone);
        }
        let status = resp.status();
        let text = resp.text().await.map_err(|e| {
            GetPermissionsError::Transport(
                format!("{path}: failed reading response body: {e}").into(),
            )
        })?;
        if !status.is_success() {
            return Err(GetPermissionsError::Transport(
                format!("{path} -> {status}: {text}").into(),
            ));
        }
        let value: Value = serde_json::from_str(&text).map_err(|e| {
            GetPermissionsError::Transport(
                format!("{path}: invalid JSON response ({e}): {text}").into(),
            )
        })?;
        let data = Self::data_field(path, value).map_err(GetPermissionsError::Transport)?;
        serde_json::from_value(data).map_err(|e| GetPermissionsError::Transport(Box::new(e)))
    }

    pub async fn list_messages(&self, session_id: &str) -> Result<Vec<Message>> {
        self.list_messages_query(session_id, None).await
    }

    /// `GET /session/{id}/message?limit=1` — the session's single newest
    /// message, cheaply. The message list is newest-first by `time.created`
    /// (SPEC.md §1), so this is the same "latest message" `list_messages`
    /// would otherwise require a full-history fetch to find; verified live
    /// (T10) against opencode2 `beta-17823` to return exactly one message
    /// and to honor the same ordering. Used to decide whether a turn has
    /// gone terminal without paying for the full message history on every
    /// observation of every session (`is_running`, `dashboard::opencode`).
    pub async fn list_latest_message(&self, session_id: &str) -> Result<Vec<Message>> {
        self.list_messages_query(session_id, Some(1)).await
    }

    async fn list_messages_query(
        &self,
        session_id: &str,
        limit: Option<u32>,
    ) -> Result<Vec<Message>> {
        let path = match limit {
            Some(limit) => format!("/session/{session_id}/message?limit={limit}"),
            None => format!("/session/{session_id}/message"),
        };
        let resp = self.request(reqwest::Method::GET, &path, None).await?;
        let data = Self::data_field(&path, resp)?;
        Ok(serde_json::from_value(data)?)
    }

    /// Convenience: fetch messages once and extract the latest assistant
    /// turn's output text AND its failure reason (if any). Used by both the
    /// sync tool paths and the SSE consumer so the "how do we read
    /// opencode's message shape" logic lives in exactly one place.
    pub async fn final_turn(&self, session_id: &str) -> Result<FinalTurn> {
        let messages = self.list_messages(session_id).await?;
        Ok(FinalTurn {
            text: latest_assistant_text(&messages),
            error: latest_assistant_error(&messages),
        })
    }

    /// `GET /session` with a raised page size. The server defaults to 50
    /// with no `limit` param — fine at this crate's original ~8-session
    /// design center, but silently wrong at real multi-project scale: a
    /// project's own sessions can fall entirely off an unscoped call if
    /// 50+ sessions in *other* projects were touched more recently
    /// (confirmed live: `opencode-mcp`'s dashboard was missing a
    /// `de-platform` session for exactly this reason). `limit=500` is
    /// confirmed to work against the real server (verified by hand); true
    /// cursor pagination past that would be the next step if a single
    /// project ever plausibly holds 500+ sessions, which no observed
    /// workspace does today. Shared by both `list_sessions` callers
    /// (`opencode-bridge` and `dashboard`) — both want "give me
    /// everything," neither wants the silent 50-item cap.
    pub async fn list_sessions(&self) -> Result<Vec<SessionInfo>> {
        let resp = self
            .request(reqwest::Method::GET, "/session?limit=500", None)
            .await?;
        let data = Self::data_field("/session", resp)?;
        Ok(serde_json::from_value(data)?)
    }

    pub async fn list_models(&self) -> Result<Vec<ModelInfo>> {
        let resp = self.request(reqwest::Method::GET, "/model", None).await?;
        let data = Self::data_field("/model", resp)?;
        Ok(serde_json::from_value(data)?)
    }

    pub async fn list_agents(&self) -> Result<Vec<AgentInfo>> {
        let resp = self.request(reqwest::Method::GET, "/agent", None).await?;
        let data = Self::data_field("/agent", resp)?;
        Ok(serde_json::from_value(data)?)
    }

    /// Opens the global SSE stream. The caller (sse.rs) owns reading it.
    /// Uses `None` for the HTTP-layer timeout so a healthy long-lived SSE
    /// stream isn't killed by the client's default per-request timeout —
    /// per-read idle timeouts live in `sse.rs` for the half-open-TCP case.
    pub async fn events(&self) -> Result<reqwest::Response> {
        match self
            .send_raw(reqwest::Method::GET, "/event", None, None)
            .await
        {
            Ok(resp) if resp.status().is_success() => Ok(resp),
            Ok(resp) => Err(format!("/event -> {}", resp.status()).into()),
            Err(SendError::Fatal(e)) => Err(e),
            Err(SendError::Retryable(reason)) => {
                eprintln!("[bridge] opencode: {reason} on /event — re-pairing once and retrying");
                self.repair()
                    .await
                    .map_err(|e| format!("re-pair after {reason} failed: {e}"))?;
                match self
                    .send_raw(reqwest::Method::GET, "/event", None, None)
                    .await
                {
                    Ok(resp) if resp.status().is_success() => Ok(resp),
                    Ok(resp) => Err(format!("/event -> {}", resp.status()).into()),
                    Err(SendError::Fatal(e)) => Err(e),
                    Err(SendError::Retryable(reason2)) => {
                        Err(format!("opencode server unreachable — re-pair (/event still {reason2} after re-pairing)").into())
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Shape captured live: `opencode2 api get /api/session` against my own
    /// running opencode2 background service (`opencode2 v0.0.0-beta-19234`),
    /// `GET /api/session`. Real response excerpt (one session object,
    /// unedited field shape):
    ///
    /// ```json
    /// {"id":"ses_f54abdb23ffe6OxLXfIgaVKAIE", ...,
    ///  "model":{"id":"gpt-5.6-luna","providerID":"openai","variant":"xhigh"},
    ///  "cost":0,
    ///  "tokens":{"input":126257,"output":1134,"reasoning":11638,
    ///            "cache":{"read":252928,"write":0}}, ...}
    /// ```
    ///
    /// `reasoning` is deliberately non-zero and independent of
    /// `input`/`output`/`cache` in this fixture, mirroring the real capture,
    /// since a smaller/degenerate placeholder would not catch a mistaken
    /// field mapping (e.g. `reasoning` accidentally read as `output`).
    fn live_session_json() -> &'static str {
        r#"{
            "id": "ses_example",
            "projectID": "deadbeef",
            "agent": "build",
            "model": {"id": "gpt-5.6-sol", "providerID": "openai", "variant": "medium"},
            "cost": 0,
            "tokens": {"input": 843, "output": 35, "reasoning": 165216, "cache": {"read": 11648, "write": 3}},
            "time": {"created": 1789578647144, "updated": 1789578661393},
            "title": "Example session",
            "location": {"directory": "/tmp/example"}
        }"#
    }

    #[test]
    fn session_info_types_model_and_tokens_from_a_live_capture() {
        let info: SessionInfo =
            serde_json::from_str(live_session_json()).expect("real captured shape must parse");

        let model = info.model.expect("model must be present");
        assert_eq!(model.id, "gpt-5.6-sol");
        assert_eq!(model.provider_id, "openai");

        assert_eq!(info.tokens.input, 843);
        assert_eq!(info.tokens.output, 35);
        assert_eq!(info.tokens.reasoning, 165216);
        assert_eq!(info.tokens.cache.read, 11648);
        assert_eq!(info.tokens.cache.write, 3);
    }

    /// A session response missing `model`/`tokens` entirely (older server, or
    /// a session type this adapter has not seen) must not fail to
    /// deserialize — both fields degrade to their zero/`None` default rather
    /// than dropping the whole session.
    #[test]
    fn session_info_defaults_model_and_tokens_when_absent() {
        let json = r#"{
            "id": "ses_bare",
            "cost": 0,
            "time": {"created": 0, "updated": 0}
        }"#;
        let info: SessionInfo = serde_json::from_str(json).expect("minimal shape must parse");
        assert!(info.model.is_none());
        assert_eq!(info.tokens.input, 0);
        assert_eq!(info.tokens.output, 0);
        assert_eq!(info.tokens.reasoning, 0);
        assert_eq!(info.tokens.cache.read, 0);
        assert_eq!(info.tokens.cache.write, 0);
    }

    /// Live-captured shape (T10, opencode2 `beta-17823`): an assistant
    /// message that completed normally carries `"finish": "stop"` alongside
    /// its `content`; a user message never carries `finish` at all.
    #[test]
    fn message_types_finish_from_a_live_capture() {
        let json = r#"{
            "type": "assistant",
            "time": {"created": 1789830296710},
            "content": [{"type": "text", "text": "pong"}],
            "finish": "stop",
            "rawFinish": "stop"
        }"#;
        let message: Message = serde_json::from_str(json).expect("real captured shape must parse");
        assert_eq!(message.finish.as_deref(), Some("stop"));
    }

    /// A user message, or an assistant message from a server that predates
    /// this field, must still deserialize — `finish` degrades to `None`
    /// rather than failing the whole message.
    #[test]
    fn message_defaults_finish_when_absent() {
        let json = r#"{"type": "user", "time": {"created": 0}}"#;
        let message: Message = serde_json::from_str(json).expect("minimal shape must parse");
        assert!(message.finish.is_none());
    }

    fn message(kind: &str, created: i64, finish: Option<&str>, error: bool) -> Message {
        Message {
            kind: kind.to_string(),
            time: MessageTime { created },
            content: vec![],
            error: error.then(|| MessageError {
                kind: "provider.unknown".to_string(),
                message: "boom".to_string(),
                status: None,
            }),
            finish: finish.map(str::to_string),
        }
    }

    #[test]
    fn latest_turn_evidence_reports_an_absent_history_as_absent() {
        // T19 v3 Rule 1: a session with no message data yet (never prompted,
        // or a probe that returned nothing) claims nothing at all. It is NOT
        // evidence that a turn is running.
        assert_eq!(latest_turn_evidence(&[]), LatestTurnEvidence::Absent);
    }

    #[test]
    fn latest_turn_evidence_reports_non_assistant_work_as_such() {
        // An outstanding request; the wire says nothing about whether a turn is
        // running for it — an earlier assistant message's own finish state is
        // not evidence about the newer user message.
        let messages = vec![
            message("assistant", 1, Some("stop"), false),
            message("user", 2, None, false),
        ];
        assert_eq!(
            latest_turn_evidence(&messages),
            LatestTurnEvidence::NonAssistantMessage
        );
    }

    #[test]
    fn latest_turn_evidence_treats_other_wire_kinds_as_non_assistant() {
        // Observed live on `beta-17823`: a session's newest message can be a
        // bookkeeping kind rather than `user`/`assistant`. It attests nothing,
        // exactly like an outstanding request.
        let messages = vec![
            message("assistant", 1, Some("stop"), false),
            message("compaction", 2, None, false),
        ];
        assert_eq!(
            latest_turn_evidence(&messages),
            LatestTurnEvidence::NonAssistantMessage
        );
    }

    #[test]
    fn latest_turn_evidence_reports_a_streaming_assistant_message_as_unfinished() {
        // The one reading that attests an open turn: an assistant message with
        // neither `finish` nor `error` set is work the wire still has open.
        let messages = vec![
            message("user", 1, None, false),
            message("assistant", 2, None, false),
        ];
        assert_eq!(
            latest_turn_evidence(&messages),
            LatestTurnEvidence::UnfinishedAssistant
        );
    }

    #[test]
    fn latest_turn_evidence_reports_a_finished_assistant_message_as_finished() {
        let messages = vec![
            message("user", 1, None, false),
            message("assistant", 2, Some("stop"), false),
        ];
        assert_eq!(
            latest_turn_evidence(&messages),
            LatestTurnEvidence::FinishedAssistant
        );
    }

    #[test]
    fn latest_turn_evidence_reports_a_failed_turn_as_finished_without_finish() {
        // A turn that failed before producing output may carry only `error`,
        // no `finish` (see `MessageError`'s doc comment) -- still terminal.
        let messages = vec![
            message("user", 1, None, false),
            message("assistant", 2, None, true),
        ];
        assert_eq!(
            latest_turn_evidence(&messages),
            LatestTurnEvidence::FinishedAssistant
        );
    }

    #[test]
    fn latest_turn_evidence_reads_by_max_created_not_list_position() {
        // Mirrors `latest_assistant_text`'s own defensive stance: don't trust
        // list order, find the newest by `time.created`. An older, finished
        // assistant message listed first must not shadow a newer, still-
        // streaming one.
        let messages = vec![
            message("assistant", 5, Some("stop"), false),
            message("assistant", 10, None, false),
        ];
        assert_eq!(
            latest_turn_evidence(&messages),
            LatestTurnEvidence::UnfinishedAssistant
        );
    }
}
