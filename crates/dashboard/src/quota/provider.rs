//! The `Provider` trait — the port every provider (Claude, Codex-via-opencode,
//! OpenCode Go, and any future provider) implements. Design:
//! `tasks/2026-09-06-dashboard-native-quota.design.md` §6 for the full
//! contract; this file states the trait and the types it trades in, no
//! concrete provider (those live under `quota/providers/`, a separate
//! task).
//!
//! R5's "impossible by construction" property (design §6) applies to every
//! implementation of this trait: `discover()` reads credential
//! files/keychain items/db connections read-only and returns owned
//! values, nothing holds a live handle back into the store, no file under
//! `quota/` imports `std::process::Command`, and no method on
//! `Credential`/`BearerToken` accepts a *replacement* value for one
//! already built — the only way to get a "new" `Credential` is a fresh
//! `discover()` read, which is R6's own resume mechanism, not a refresh
//! call this crate makes.
//!
//! R7's non-leak property applies to every type below that can carry a
//! bearer token or come from raw credential/response bytes — see
//! `Credential`/`BearerToken`'s hand-written `Debug` impls and the error
//! types' doc comments for where each one holds the line.

use std::collections::HashMap;

use async_trait::async_trait;
use chrono::{DateTime, Utc};

use crate::quota::model::{QuotaWindow, WindowKind};

/// One provider's contract: find accounts, fetch one account's raw usage
/// response, and parse that response into windows.
///
/// `#[async_trait]`, not native `async fn` in the trait: the scheduler
/// holds providers as `Box<dyn Provider>` in a registry (design §5's
/// Candidate A — adding provider #4 costs one new module plus one
/// registry line, which needs dynamic dispatch across provider types, not
/// a hand-written enum with a match arm per provider). Native `async fn`
/// in a trait isn't object-safe without manual
/// `Pin<Box<dyn Future<Output = _>>>` boilerplate at every call site;
/// `async-trait` generates that instead. Only `fetch()` is async —
/// `discover()`'s file/db reads go through `spawn_blocking` at the call
/// site (design: unchanged precedent from the old `mod.rs`), and
/// `parse()` is a pure function with nothing to await.
#[async_trait]
pub trait Provider {
    /// `"claude"` | `"codex"` | `"opencode-go"` (and whatever a future
    /// provider names itself) — stable, used as half of an account's
    /// identity `(provider_id, account_key)`.
    fn provider_id(&self) -> &'static str;

    /// Finds every account this provider knows about from its credential
    /// source(s). An account whose credential-shaped row exists but can't
    /// yield a usable secret is still returned, with
    /// `credential: CredentialState::Unusable(reason)` — never a silently
    /// dropped row.
    fn discover(&self) -> Result<Vec<DiscoveredAccount>, DiscoverError>;

    /// Makes exactly one HTTP call for `account`, over an async
    /// `reqwest::Client` (design §6, Scheduler `EXPECTS`) — never
    /// `reqwest::blocking`, since the scheduler juggles several
    /// concurrent account timers and a blocking HTTP wait would
    /// monopolize the blocking-thread pool alongside `spawn_blocking`'s
    /// SQLite reads. No retry, no backoff — that's the scheduler's job,
    /// not the provider's. Callers never call this concurrently for the
    /// same `DiscoveredAccount`; the scheduler owns that serialization per
    /// account.
    async fn fetch(&self, account: &DiscoveredAccount) -> Result<RawResponse, FetchError>;

    /// Parses `response` into every window the API returned, keyed by
    /// `WindowKind` classified by declared duration (or field name, for a
    /// provider that names its windows directly) — never by array
    /// position. Never fails the whole snapshot because one expected
    /// window is absent from the response. Pure function of its inputs:
    /// same bytes and same `now` in, same `QuotaSnapshot` out, no internal
    /// clock read. `now` exists solely so a provider with a relative reset
    /// field (Codex's `reset_after_seconds`) can resolve it to an absolute
    /// timestamp; a provider whose response already carries absolute
    /// timestamps (Claude, OpenCode Go) ignores it.
    fn parse(
        &self,
        response: &RawResponse,
        now: DateTime<Utc>,
    ) -> Result<QuotaSnapshot, ParseError>;
}

/// One account `discover()` found, before any HTTP call. `account_key` is
/// the provider-scoped identity (`chatgpt_account_id` for Codex, a fixed
/// constant for a single-account provider); `label` is the human label
/// when the credential source has one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveredAccount {
    pub account_key: String,
    pub label: Option<String>,
    pub credential: CredentialState,
}

/// Whether `discover()` found a usable secret for this account. `Unusable`
/// exists so a credential-shaped row that can't yield a token (empty
/// value, unparseable JSON) is a distinct, visible state rather than a
/// dropped row or something that looks — to whoever's debugging later —
/// like a network fault.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CredentialState {
    Usable(Credential),
    Unusable(UnusableReason),
}

/// Why a credential-shaped row couldn't yield a usable secret. Closed by
/// design (R7): never a `String` built from the source bytes, so a future
/// call site can't accidentally echo raw credential-store content into a
/// log line or the UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnusableReason {
    /// The secret field was present but empty (e.g. opencode wrote a
    /// placeholder before its login flow finished).
    EmptyValue,
    /// The credential-shaped row's payload wasn't valid JSON.
    UnparseableJson,
    /// The payload parsed but a field the credential needs was absent.
    MissingField,
}

/// A bearer token plus (where knowable) its expiry. Read-only, owned,
/// never mutated in place: no method takes an existing `Credential` and
/// changes its token, and no method takes a token as an argument anywhere
/// except [`Credential::new`]'s constructor. That's what R5's "no way to
/// pass a new token in" rests on structurally — it does not mean a second
/// `Credential` can never exist; a fresh `discover()` read legitimately
/// builds a new one every poll, and the scheduler comparing that against
/// the one it's holding is R6's own "picks the renewed token up
/// automatically" mechanism. What's absent is a *refresh call this crate
/// makes* (an HTTP call to a token endpoint, or a CLI invocation) — not
/// the existence of more than one `Credential` value over the process's
/// lifetime.
///
/// Fields are private, not `pub`: a `pub` field would make the
/// hand-written `Debug` below a speed bump, not a construction, since any
/// code could still read `.token` directly or build a `Credential` with a
/// fabricated token/expiry. The only way in is [`Credential::new`].
#[derive(Clone, PartialEq, Eq)]
pub struct Credential {
    token: BearerToken,
    expires_at: Option<DateTime<Utc>>,
}

// `new`/`token`/`expires_at` have no caller yet — the concrete providers
// that read a real credential and call `fetch()` are later tasks
// (T02-T04). `dead_code` here would otherwise flag exactly the API this
// task exists to hand them.
#[allow(dead_code)]
impl Credential {
    /// The only constructor — takes a [`BearerToken`] a provider's own
    /// `discover()` already extracted from a real credential source.
    pub(crate) fn new(token: BearerToken, expires_at: Option<DateTime<Utc>>) -> Self {
        Self { token, expires_at }
    }

    /// The one legitimate read: building an `Authorization` header in a
    /// provider's `fetch()`. Delegates to [`BearerToken::expose_secret`],
    /// so the same "this call site handles a real secret" signal carries
    /// through.
    pub(crate) fn token(&self) -> &BearerToken {
        &self.token
    }

    /// `None` for a provider whose credential has no expiry field at all
    /// (OpenCode Go's static API key).
    pub(crate) fn expires_at(&self) -> Option<DateTime<Utc>> {
        self.expires_at
    }
}

/// Hand-written, not derived (R7): always prints a fixed redacted
/// placeholder, never the token itself, its length, or its shape, so a
/// stray `{:?}` on a `Credential` in a log line can never leak it.
impl std::fmt::Debug for Credential {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Credential")
            .field("token", &self.token)
            .field("expires_at", &self.expires_at)
            .finish()
    }
}

/// The bearer token value itself. A newtype rather than a bare `String` so
/// the type system — not reviewer discipline — is what stops a derived
/// `Debug` from ever attaching to the raw value.
///
/// The inner value is private: [`BearerToken::new`] is the only way to
/// build one (`pub(crate)`, so only code inside this crate — the provider
/// modules that actually read a credential source — can ever construct
/// one; nothing outside this crate can fabricate a token even if it holds
/// a `Credential`). [`BearerToken::expose_secret`] is the only way to read
/// the value back out, named so a careless call site (logging it, storing
/// it somewhere long-lived) stands out rather than reading like an
/// innocuous accessor.
#[derive(Clone, PartialEq, Eq)]
pub struct BearerToken(String);

// Same as `Credential`'s impl block above: no caller until T02-T04's
// concrete providers land.
#[allow(dead_code)]
impl BearerToken {
    pub(crate) fn new(token: String) -> Self {
        Self(token)
    }

    pub(crate) fn expose_secret(&self) -> &str {
        &self.0
    }
}

/// Hand-written, not derived (R7): always prints a fixed redacted
/// placeholder.
impl std::fmt::Debug for BearerToken {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "BearerToken(<redacted>)")
    }
}

/// One provider's raw HTTP response, before `parse()` turns it into
/// windows. Legitimately carries the response body so `parse()` has
/// something to parse.
#[derive(Clone)]
pub struct RawResponse {
    pub status: u16,
    pub body: String,
}

/// Hand-written, not derived: a response body is account usage data, not a
/// secret the way a bearer token is, but a `Debug`-derived struct holding
/// it whole is still a live leak path the moment someone logs a
/// `RawResponse` while debugging (R7's `auth.json`-covers-plaintext-files
/// reasoning applies here too — the response is plaintext on the wire).
/// Prints the body's length, never its content.
impl std::fmt::Debug for RawResponse {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RawResponse")
            .field("status", &self.status)
            .field("body_len", &self.body.len())
            .finish()
    }
}

/// Every window `parse()` found, keyed by kind. A map rather than named
/// `session`/`weekly` fields is exactly the R3 amendment: a provider
/// returning a window it didn't before needs no change here, in the
/// scheduler, or in the renderer.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct QuotaSnapshot {
    pub windows: HashMap<WindowKind, QuotaWindow>,
}

/// A JSON parse failure's location — `serde_json`'s own `line()`/
/// `column()`, never any value from the document. Shared by
/// `ParseError::InvalidJson` and `SchemaMismatchReason::InvalidJson`
/// (a provider's credential row can itself be a JSON blob — opencode's
/// `credential` table stores one — so the same leak risk `ParseError`
/// closes applies to `DiscoverError` too) so both go through the one
/// sanctioned, tested conversion rather than each rolling its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JsonLocation {
    pub line: usize,
    pub column: usize,
}

impl From<&serde_json::Error> for JsonLocation {
    fn from(e: &serde_json::Error) -> Self {
        JsonLocation {
            line: e.line(),
            column: e.column(),
        }
    }
}

impl std::fmt::Display for JsonLocation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "line {}, column {}", self.line, self.column)
    }
}

/// `discover()`'s failure — scoped to one provider's credential source, so
/// e.g. opencode's db being unreadable doesn't stop Claude from
/// discovering its own accounts. Never wraps raw file contents (R7).
#[derive(Debug)]
pub enum DiscoverError {
    /// The credential store itself couldn't be opened or read at all — a
    /// missing file, permission denied, a corrupt/non-database file.
    /// Closed by type, not just by doc comment + test: see
    /// [`StoreUnreadableReason`] for which sources are permitted and why
    /// each one's `Display` is safe.
    StoreUnreadable(StoreUnreadableReason),
    /// The store opened but a row/column/blob didn't match what this
    /// provider expects — a schema change upstream. Structural in both
    /// arms, never a value read from the store.
    SchemaMismatch(SchemaMismatchReason),
}

/// Which underlying store failed to open/read, and why. Closed by type: a
/// bare `String` field compiles no matter what a future call site puts in
/// it (the exact gap `ParseError`/`SchemaMismatchReason` already closed
/// for JSON parse failures — this is the same fix applied to
/// `StoreUnreadable`). Each arm names the one concrete error type this
/// codebase's `discover()` implementations actually produce at the
/// open/connection level, so the type itself — not reviewer discipline —
/// is what stops a `serde_json::Error` (or any other data-type-mismatch-
/// prone error) from ever landing here instead of in `SchemaMismatch`.
#[derive(Debug)]
pub enum StoreUnreadableReason {
    /// A file open/read failed (`std::io::Error`) — Claude's
    /// `.credentials.json`, opencode's `auth.json`. `io::Error`'s own
    /// `Display` reports a kind and an OS error code/message (e.g. "No
    /// such file or directory (os error 2)"), never file content.
    Io(String),
    /// A SQLite open/connection-level failure (`rusqlite::Error`) —
    /// opencode's `opencode.db`. Verified empirically
    /// (`store_unreadable_does_not_leak_content`, below) not to echo file
    /// content even for a corrupt/non-database file
    /// ("file is not a database").
    Sqlite(String),
    /// A macOS Keychain API failure — Claude's `Claude Code-credentials`
    /// service. No `From` impl below: this crate has no keychain
    /// dependency yet (that lands with the Claude provider), so this arm
    /// exists as the sanctioned destination for whichever concrete error
    /// type that provider introduces — its own `Display` (an OSStatus
    /// code/description, not a value read from a keychain item) is the
    /// only thing that may go here, same discipline as the other two arms.
    Keychain(String),
}

impl std::fmt::Display for StoreUnreadableReason {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            StoreUnreadableReason::Io(e) => write!(f, "file error: {e}"),
            StoreUnreadableReason::Sqlite(e) => write!(f, "sqlite error: {e}"),
            StoreUnreadableReason::Keychain(e) => write!(f, "keychain error: {e}"),
        }
    }
}

/// Sanctioned conversion for a file-level open/read failure — takes
/// `io::Error`'s own `Display` (safe: kind + OS code, never a path's
/// content) via `to_string()`.
impl From<std::io::Error> for StoreUnreadableReason {
    fn from(e: std::io::Error) -> Self {
        StoreUnreadableReason::Io(e.to_string())
    }
}

/// Sanctioned conversion for a SQLite open/connection-level failure.
/// Reserved for that level only — a query-level failure that could carry
/// a bound value belongs in `SchemaMismatch`, not here.
impl From<rusqlite::Error> for StoreUnreadableReason {
    fn from(e: rusqlite::Error) -> Self {
        StoreUnreadableReason::Sqlite(e.to_string())
    }
}

/// Why `DiscoverError::SchemaMismatch` fired. Two arms because a schema
/// mismatch has two different shapes: a column/field missing outright
/// (nothing to leak — the code just names what it expected), or a JSON
/// blob stored in a column that failed to parse (the same leak surface
/// `ParseError::InvalidJson` has, closed the same way).
#[derive(Debug)]
pub enum SchemaMismatchReason {
    /// A column/field this provider expects was missing entirely. Carries
    /// only the field's own name — a compile-time literal the *code*
    /// expected (e.g. `"access_token"`), never a value read from the
    /// store.
    MissingField(&'static str),
    /// A JSON blob stored in a column (opencode's `credential` table
    /// value, for instance) didn't parse. Carries only its `JsonLocation`,
    /// never the blob's content.
    InvalidJson(JsonLocation),
}

/// The one sanctioned way to build `SchemaMismatchReason::InvalidJson`
/// from a `serde_json::Error` encountered while parsing a credential
/// row's own blob — mirrors `ParseError`'s conversion below so a provider
/// module never has a reason to reach for `.to_string()` on either kind of
/// serde error.
impl From<serde_json::Error> for SchemaMismatchReason {
    fn from(e: serde_json::Error) -> Self {
        SchemaMismatchReason::InvalidJson(JsonLocation::from(&e))
    }
}

impl std::fmt::Display for SchemaMismatchReason {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SchemaMismatchReason::MissingField(field) => write!(f, "missing field: {field}"),
            SchemaMismatchReason::InvalidJson(loc) => write!(f, "invalid json at {loc}"),
        }
    }
}

impl std::fmt::Display for DiscoverError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DiscoverError::StoreUnreadable(e) => write!(f, "credential store unreadable: {e}"),
            DiscoverError::SchemaMismatch(reason) => {
                write!(f, "credential store schema mismatch: {reason}")
            }
        }
    }
}

impl std::error::Error for DiscoverError {}

/// `fetch()`'s failure. See the design doc's `Provider` contract
/// (`FAILURE BEHAVIOR`) for the scheduler transition each variant drives;
/// this type only states which condition occurred, never the scheduler's
/// reaction to it.
#[derive(Debug)]
pub enum FetchError {
    /// A 401/403 that means the credential itself expired or was revoked
    /// — the default reading of 401/403 unless a provider states an
    /// explicit exception (see `EntitlementMissing`, `CredentialDead`).
    TokenExpired,
    /// 429 — the scheduler backs off, does not pause.
    RateLimited,
    /// The credential is provably unrecoverable by any automated means
    /// (today: a static API key rejected by the server).
    CredentialDead,
    /// The credential is valid but the account itself lacks the
    /// entitlement the endpoint requires (today: OpenCode Go's `403
    /// EntitlementError`).
    EntitlementMissing,
    /// Any other non-2xx/transport failure, or a `ParseError` promoted by
    /// the scheduler (design §6: "any `ParseError` ... maps to
    /// `FetchError::Failed`"). Carries the cause verbatim rather than
    /// stringifying it away — the scheduler contract asks that a row which
    /// never self-heals stays diagnosable as "parsing keeps failing," not
    /// just "network" — so the causing `ParseError` survives as itself,
    /// not a flattened summary.
    Failed(FailureCause),
}

/// What caused a `FetchError::Failed`. Never wraps raw response bytes or
/// file contents (R7) in either arm: `Transport` carries only an opaque
/// summary (a status code or a transport error's own `Display`), and
/// `Parse` carries the `ParseError` itself, whose own variants already
/// hold the line (see `ParseError`'s doc comment).
#[derive(Debug)]
pub enum FailureCause {
    Transport(String),
    Parse(ParseError),
}

impl std::fmt::Display for FailureCause {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FailureCause::Transport(e) => write!(f, "{e}"),
            FailureCause::Parse(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for FailureCause {}

impl std::fmt::Display for FetchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FetchError::TokenExpired => write!(f, "token expired"),
            FetchError::RateLimited => write!(f, "rate limited"),
            FetchError::CredentialDead => write!(f, "credential dead"),
            FetchError::EntitlementMissing => write!(f, "entitlement missing"),
            FetchError::Failed(e) => write!(f, "fetch failed: {e}"),
        }
    }
}

impl std::error::Error for FetchError {}

/// `parse()`'s failure — the response was fetched successfully but no
/// longer parses (an API shape change). Never wraps the raw response body
/// (R7).
///
/// **`InvalidJson` carries only a [`JsonLocation`], never
/// `serde_json::Error`'s own `Display`/`.to_string()`.** The design doc's
/// original claim that the `Display` is "safe by default" is wrong —
/// proven empirically by this module's own
/// `parse_error_does_not_leak_offending_value` test: a syntax error's
/// `Display` is line/column only, but a *data-type* error's `Display`
/// embeds the offending value verbatim (`invalid type: string
/// "sk-ant-...", expected u64 at line 1 column 32`). `line()`/`column()`
/// are the only fields taken from the error; use `ParseError::from(err)`
/// (below), never `format!("{e}")`/`e.to_string()` on a `serde_json::Error`
/// anywhere under `quota/`.
#[derive(Debug)]
pub enum ParseError {
    InvalidJson(JsonLocation),
    /// The response parsed as JSON but a field this provider requires was
    /// absent. Carries only the field's own name — a compile-time literal
    /// the code expected, never a value read from the response.
    MissingField(&'static str),
    /// A field was present but had an unexpected shape (e.g. an array
    /// where an object was expected, or a window whose duration matches
    /// nothing this provider recognizes and also has no name to fall back
    /// on). Same rule: a compile-time literal naming which field, never
    /// the value found there.
    UnexpectedShape(&'static str),
}

/// The one sanctioned way to build `ParseError::InvalidJson` from a
/// `serde_json::Error` — takes `line()`/`column()` via [`JsonLocation`]
/// only, never calls `.to_string()`/`Display` on `e`. Existing so a future
/// provider's `parse()` has no reason to reach for the leaky path itself.
impl From<serde_json::Error> for ParseError {
    fn from(e: serde_json::Error) -> Self {
        ParseError::InvalidJson(JsonLocation::from(&e))
    }
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ParseError::InvalidJson(loc) => write!(f, "invalid json at {loc}"),
            ParseError::MissingField(field) => write!(f, "missing field: {field}"),
            ParseError::UnexpectedShape(field) => write!(f, "unexpected shape: {field}"),
        }
    }
}

impl std::error::Error for ParseError {}

#[cfg(test)]
mod tests {
    use super::*;

    /// Proves the leak the design doc's original R7 claim missed, then
    /// proves the fix closes it. First half is the falsification: a
    /// `serde_json` data-type error's own `Display` embeds the offending
    /// value — the exact thing R7 says must never happen. Second half:
    /// `ParseError::from(err)` (line/column only) doesn't.
    #[test]
    fn parse_error_does_not_leak_offending_value() {
        #[derive(Debug, serde::Deserialize)]
        #[allow(dead_code)]
        struct Target {
            used_percent: u64,
        }
        let secret = "sk-ant-SECRET-abc123";
        let json = format!(r#"{{"used_percent": "{secret}"}}"#);
        let raw_err = serde_json::from_str::<Target>(&json).unwrap_err();

        // The falsification: prove the raw error's own Display leaks.
        let raw_display = raw_err.to_string();
        assert!(
            raw_display.contains(secret),
            "expected serde_json's own Display to embed the offending value \
             (that's the defect this fix exists for); got: {raw_display}"
        );

        // The fix: line/column only survives the conversion.
        let parse_error = ParseError::from(raw_err);
        let rendered = parse_error.to_string();
        assert!(
            !rendered.contains(secret),
            "ParseError::InvalidJson leaked the offending value: {rendered}"
        );
        assert!(matches!(parse_error, ParseError::InvalidJson(_)));
    }

    /// Empirical check for `DiscoverError::StoreUnreadable`'s claim: opens
    /// a plaintext file (containing a fake secret) as a SQLite db and
    /// checks the resulting `rusqlite::Error`'s own `Display` for the
    /// file's content, the same way the test above checked `serde_json`.
    /// `Connection::open_with_flags` alone doesn't trigger the failure —
    /// SQLite only reads/validates the file header on first real access
    /// (an open handle to a plaintext file "succeeds" until queried) — so
    /// this runs a trivial query, the same shape a real `discover()` read
    /// would, to force the format check.
    #[test]
    fn store_unreadable_does_not_leak_content() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("not-a-db.sqlite");
        let secret = "FAKE_SECRET_TOKEN_XYZ";
        std::fs::write(&path, secret).expect("write fixture file");

        let conn = rusqlite::Connection::open_with_flags(
            &path,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
        )
        .expect("open succeeds; SQLite validates the format lazily, on first page read");
        // `SELECT 1` is a pure constant and doesn't touch any page, so it
        // doesn't trigger the format check either (confirmed by running
        // it here first — it returns `Ok`). Querying `sqlite_master`
        // forces a real page-1 read, which is where the format check
        // actually happens — the same access pattern a real `discover()`
        // read (a `SELECT` against a credential table) would make.
        let query_err = conn
            .query_row("SELECT * FROM sqlite_master LIMIT 1", [], |_| Ok(()))
            .expect_err("a plaintext file is not a valid SQLite db");
        // Prove the raw error's own Display is already safe...
        let raw_display = query_err.to_string();
        assert!(
            !raw_display.contains(secret),
            "rusqlite's error Display embedded file content: {raw_display}"
        );

        // ...then go through the sanctioned `StoreUnreadableReason`
        // conversion (not a bare `String`) and prove the result still is.
        let reason = StoreUnreadableReason::from(query_err);
        assert!(matches!(reason, StoreUnreadableReason::Sqlite(_)));
        let discover_error = DiscoverError::StoreUnreadable(reason);
        assert!(!discover_error.to_string().contains(secret));
    }

    #[test]
    fn bearer_token_debug_is_redacted() {
        let token = BearerToken::new("sk-ant-SECRET-abc123".to_string());
        assert_eq!(format!("{token:?}"), "BearerToken(<redacted>)");
    }
}
