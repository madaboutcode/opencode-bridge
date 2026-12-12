# T01 — Shared OAuth primitives

**Contract version** — 1

**Context** — goal: create the provider-neutral OAuth trust boundary, secret-safe data types, loopback callback parser/listener, and dependencies used by all later tasks · who uses it: T02 store, T03/T04 provider adapters, T05 orchestration, T06a verification · scale: one local interactive login and a small number of accounts · criticality: security-sensitive; callback acceptance, credential validity, and output redaction are release-blocking

**Authority** — delivery profile version 4; `sources/provider-oauth-authority.md` shared contract; PLAN §§5–7 and §9. All required facts are extracted below.

**Production reference** — `crates/dashboard/src/lib.rs`, `crates/dashboard/src/main.rs`, `crates/dashboard/Cargo.toml`, and secret-safe error/newtype precedent in `crates/dashboard/src/quota/provider.rs` at revision `ee63fad`. Rust MSRV is 1.75.

**Boundaries** — owns in this task: the exact files below. `oauth/mod.rs`, `lib.rs`, and `Cargo.toml` are initial shared-foundation integration points; after this task is gated they become T05's serialized integration surface. T02/T03/T04 may consume their public or `pub(crate)` APIs but must not edit them. T01 adds every dependency needed by T02–T05 and three empty internal Cargo features (`oauth-t02`, `oauth-t03`, `oauth-t04`) whose cfg declarations let each parallel task compile only its uniquely owned file without editing the shared module graph. T05 must remove these compile-only features/cfgs and make all three modules unconditional at the join.

**Conventions** — no secret-bearing type derives `Debug`; errors carry closed categories/status/location only, never rejected values, URLs, response bodies, provider descriptions, tokens, codes, verifier, or state. Public Rust docs and a module `CONTRACT` block state guarantees/expects/failure behavior. No new error-handling crate. Use existing `chrono`, `reqwest`, `serde`, `serde_json`, `tokio`, and `async-trait`.

**Skills to read and apply** — `code-quality`, `writing-unit-tests`

**Gate** — report-only refine-loop

**Dependencies** — A00 only

## File tree

```text
crates/dashboard/Cargo.toml                                      # modify once: enable chrono serde; add base64 0.22, rand 0.8, sha2 0.10 and empty oauth-t02/oauth-t03/oauth-t04 features
crates/dashboard/src/lib.rs                                     # modify once: `pub mod oauth;`, no re-exports
crates/dashboard/src/oauth/mod.rs                               # create: declarations/re-exports only in T01
crates/dashboard/src/oauth/pkce.rs                              # create
crates/dashboard/src/oauth/callback.rs                          # create
crates/dashboard/src/oauth/credential.rs                        # create
crates/dashboard/src/oauth/provider.rs                          # create
```

No standalone files under `crates/dashboard/tests/` are created by T01; focused tests live beside their unit.

## Import and dependency boundary

- `pkce.rs`: standard formatting only; `base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine}`, `rand::{rngs::OsRng, RngCore}`, `sha2::{Digest, Sha256}`.
- `callback.rs`: `std::{fmt, net::Ipv4Addr, time::Duration}`, `tokio::{io::{AsyncReadExt, AsyncWriteExt}, net::TcpListener, time::timeout}`, and `reqwest::Url` only for URL/query decoding. It imports `PkceSession`/secret wrappers from sibling modules; it does not import a concrete provider or store.
- `credential.rs`: `chrono::{DateTime, Duration, Utc}`, serde derives, and `Provider` from `provider.rs`.
- `provider.rs`: `async_trait::async_trait`, `chrono::{DateTime, Utc}`, sibling callback/credential/PKCE types. It does not import concrete provider modules, Keychain, CLI, TUI, quota, adapters, logging, or filesystem APIs.
- `chrono` remains version `0.4` but gains its `serde` feature because Keychain JSON contains `DateTime<Utc>`; preserve existing default features. No other existing dependency feature changes.
- `Cargo.toml` defines `oauth-t02 = []`, `oauth-t03 = []`, and `oauth-t04 = []` without making them default. They are task-isolation compile seams only, not product capability flags. T05 removes them after the join.
- Native Keychain code is not added here. Browser launch is not added here.

## Skeleton

```rust
// crates/dashboard/src/oauth/mod.rs
//! CONTRACT: provider-neutral OAuth boundary; no TUI/quota/harness coupling.
pub mod callback;
#[cfg(feature = "oauth-t03")]
pub mod claude;
pub mod credential;
#[cfg(feature = "oauth-t02")]
pub mod keychain;
#[cfg(feature = "oauth-t04")]
pub mod openai;
pub mod pkce;
pub mod provider;

pub use callback::{AuthorizationCode, BoundCallback, CallbackAddress, CallbackResult};
pub use credential::{AccountIdentity, AccountSummary, CredentialValidationError, StoredCredential};
pub use pkce::PkceSession;
pub use provider::{AuthorizationErrorCode, AuthorizationRequest, CredentialStore, OAuthError, OAuthProvider, Provider, ProviderOperation, StoreError};
```

```rust
// crates/dashboard/src/oauth/pkce.rs
pub struct PkceSession { verifier: String, challenge: String, state: String }

impl PkceSession {
    pub fn generate() -> Result<Self, OAuthError>;
    pub fn challenge(&self) -> &str;
    pub fn state(&self) -> &str;
    pub(crate) fn expose_verifier(&self) -> &str;
    pub(crate) fn from_parts_for_test(verifier: String, state: String) -> Result<Self, OAuthError>;
    // generate:
    // 1. Fill separate 32-byte buffers from OsRng for verifier and state.
    // 2. Encode both with unpadded URL-safe base64 (43 characters each).
    // 3. SHA-256 the verifier bytes and encode the challenge identically.
    // 4. Validate the same invariants as the test constructor and return.
}

impl Clone for PkceSession;                 // required because AuthorizationRequest owns a session
impl PartialEq for PkceSession;             // test comparisons only; do not implement Eq via derived Debug
impl std::fmt::Debug for PkceSession;       // fixed redacted fields, no lengths/shapes
```

```rust
// crates/dashboard/src/oauth/callback.rs
#[derive(Clone, PartialEq, Eq)]
pub struct AuthorizationCode(String);
impl AuthorizationCode { pub(crate) fn expose_secret(&self) -> &str; }
impl std::fmt::Debug for AuthorizationCode; // fixed `<redacted>`

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallbackAddress {
    pub bind_host: Ipv4Addr,      // production value is always 127.0.0.1
    pub public_host: &'static str,// production redirect host is exactly "localhost"
    pub port: u16,
    pub path: &'static str,       // leading slash, exact provider path
}
impl CallbackAddress {
    pub fn redirect_uri(&self) -> String;
    pub fn validate(&self) -> Result<(), OAuthError>;
}

pub struct BoundCallback { listener: TcpListener, address: CallbackAddress }
impl BoundCallback {
    pub async fn bind(address: CallbackAddress) -> Result<Self, OAuthError>;
    pub async fn wait(self, expected_state: &str, deadline: Duration) -> Result<CallbackResult, OAuthError>;
    // bind: validate fixed loopback address/path, bind before returning, map failure to category-only CallbackBind.
    // wait:
    // 1. Apply one timeout to accept + bounded request read + response write.
    // 2. Accept exactly one connection from loopback; cap request head at 16 KiB and stop at CRLFCRLF.
    // 3. Accept only `GET <request-target> HTTP/1.0|1.1`; never put the target in errors.
    // 4. Parse/validate request-target with parse_callback_target.
    // 5. Write a fixed success or fixed failure HTML response with no dynamic values.
    // 6. Drop listener/stream and return the typed result/error.
}

pub struct CallbackResult { code: AuthorizationCode }
impl CallbackResult { pub fn into_code(self) -> AuthorizationCode; }
impl std::fmt::Debug for CallbackResult;    // redacted code

pub fn parse_callback_target(
    request_target: &str,
    expected: &CallbackAddress,
    expected_state: &str,
) -> Result<CallbackResult, OAuthError>;
// 1. Parse as a relative target using a fixed loopback base; reject absolute-form URLs/fragments.
// 2. Require exact path and no duplicate `code`, `state`, `error`, or `error_description` keys.
// 3. Require one non-empty state and compare its decoded bytes exactly to expected_state.
// 4. If `error` is present after state validation, return AuthorizationDenied with a closed code category.
// 5. Otherwise require one non-empty code and return the redacted wrapper.
```

```rust
// crates/dashboard/src/oauth/credential.rs
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AccountIdentity {
    Claude { account_id: String, org_id: String, org_name: String, user_id: String, user_email: String, user_name: String },
    OpenAi { chatgpt_account_id: String, email: String, plan_type: String, org_id: Option<String>, org_name: Option<String> },
}
impl AccountIdentity {
    pub fn email(&self) -> &str;
    pub fn validate_for(&self, provider: Provider) -> Result<(), CredentialValidationError>;
    pub fn redacted_summary(&self) -> AccountSummary;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountSummary { pub provider: Provider, pub email: String, pub plan: Option<String>, pub organization: Option<String> }

#[derive(Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct StoredCredential {
    access_token: String,
    refresh_token: String,
    issued_at: DateTime<Utc>,
    expires_in: u64,
    account: AccountIdentity,
    provider: Provider,
}
impl StoredCredential {
    pub fn new(access_token: String, refresh_token: String, issued_at: DateTime<Utc>, expires_in: u64, account: AccountIdentity, provider: Provider) -> Result<Self, CredentialValidationError>;
    pub fn validate(&self) -> Result<(), CredentialValidationError>;
    pub fn provider(&self) -> Provider;
    pub fn account(&self) -> &AccountIdentity;
    pub fn account_key(&self) -> &str; // exactly identity email
    pub fn issued_at(&self) -> DateTime<Utc>;
    pub fn expires_in(&self) -> u64;
    pub fn needs_refresh(&self, now: DateTime<Utc>) -> bool;
    pub(crate) fn expose_access_token(&self) -> &str;
    pub(crate) fn expose_refresh_token(&self) -> &str;
}
impl std::fmt::Debug for StoredCredential; // provider/account summary only; all secrets/timing detail redacted

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CredentialValidationError { EmptyAccessToken, EmptyRefreshToken, EmptyIdentityField, ProviderIdentityMismatch, ZeroLifetime, ExpiryOverflow }
```

```rust
// crates/dashboard/src/oauth/provider.rs
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Provider { Claude, OpenAi }
impl Provider {
    pub fn keychain_service(self) -> &'static str; // agentgrid-claude | agentgrid-openai
    pub fn cli_name(self) -> &'static str;         // claude | openai
}

pub struct AuthorizationRequest { url: String, callback: CallbackAddress, session: PkceSession }
impl AuthorizationRequest {
    pub(crate) fn new(url: String, callback: CallbackAddress, session: PkceSession) -> Result<Self, OAuthError>;
    pub fn url(&self) -> &str;
    pub fn callback(&self) -> &CallbackAddress;
    pub fn session(&self) -> &PkceSession;
    pub fn into_session(self) -> PkceSession;
}
impl std::fmt::Debug for AuthorizationRequest; // fixed URL/session redaction

#[async_trait]
pub trait OAuthProvider: Send + Sync {
    fn provider(&self) -> Provider;
    fn callback_address(&self) -> CallbackAddress;
    fn authorization_request(&self, session: PkceSession) -> Result<AuthorizationRequest, OAuthError>;
    async fn exchange_code(&self, callback: CallbackResult, session: PkceSession, issued_at: DateTime<Utc>) -> Result<StoredCredential, OAuthError>;
    async fn refresh(&self, credential: &StoredCredential, issued_at: DateTime<Utc>) -> Result<StoredCredential, OAuthError>;
}

pub trait CredentialStore: Send + Sync {
    fn save_new(&self, credential: &StoredCredential) -> Result<(), StoreError>;
    fn replace(&self, credential: &StoredCredential) -> Result<(), StoreError>;
    fn load_all(&self, provider: Provider) -> Result<Vec<StoredCredential>, StoreError>;
    fn delete(&self, provider: Provider, account_key: &str) -> Result<(), StoreError>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProviderOperation { Authorization, Exchange, Refresh, Identity }
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthorizationErrorCode { AccessDenied, InvalidScope, InvalidRequest, ServerError, Other }
#[derive(Debug)]
pub enum OAuthError {
    UnsupportedPlatform,
    EntropyUnavailable,
    InvalidAuthorizationRequest,
    CallbackBind,
    CallbackTimeout,
    CallbackMalformed,
    CallbackPathMismatch,
    CallbackStateMismatch,
    AuthorizationDenied(AuthorizationErrorCode),
    Network { operation: ProviderOperation, status: Option<u16> },
    InvalidTokenResponse,
    InvalidIdentity,
    CredentialInvalid(CredentialValidationError),
    Store(StoreError),
    AccountSelectorRequired,
    AccountNotFound,
    Output,
    ReloginRequired,
}
impl std::fmt::Display for OAuthError; // fixed actionable category text only
impl std::error::Error for OAuthError;

#[derive(Debug)]
pub enum StoreError { UnsupportedPlatform, Unavailable, DuplicateAccount, AccountNotFound, InvalidCredential(CredentialValidationError), InvalidStoredRecord, Serialization }
impl std::fmt::Display for StoreError; // category-only; never source bytes/provider error text
impl std::error::Error for StoreError;
```

## Behavioral contract

### PKCE and state

- `generate` returns a verifier and state each derived independently from 256 bits of OS randomness. Verifier length is 43, within RFC 7636's 43–128 range, and all three values use URL-safe base64 without padding. Challenge is exactly `BASE64URL-NOPAD(SHA256(ASCII(verifier)))`.
- Any entropy failure is `EntropyUnavailable`; no weak/fixed/time-derived fallback. `from_parts_for_test` is `pub(crate)` and validates 43–128-character RFC unreserved verifier syntax and non-empty URL-safe state before deriving the challenge.
- Secret wrappers and session/request debug output never reveal secret bytes, lengths, prefixes, or URL query values.

### Callback

- Production addresses are provider supplied but must validate to `bind_host=127.0.0.1`, `public_host="localhost"`, a nonzero port, and an absolute single path with no query/fragment.
- Listener binding completes before an authorization URL can be published by T05. `wait` is bounded (T05 supplies 120 seconds), reads at most 16 KiB, accepts exactly one request, and closes on every outcome.
- Exact decoded path and exact state are mandatory. Missing/empty/duplicate code or state, malformed percent encoding, non-GET method, oversized/incomplete request, or conflicting success/error fields fail closed. A provider denial is only classified after valid state, so an attacker cannot inject a denial on an unvalidated callback.
- Returned errors and fixed browser HTML never echo request targets, query values, descriptions, code, or state.

### Credentials

- `StoredCredential::new` and every decoded stored record validate non-empty tokens, nonzero lifetime, representable expiry arithmetic, provider/identity variant equality, and every required identity string after trimming. Identity labels are at most 512 UTF-8 bytes and contain no Unicode control characters so later CLI output cannot inject lines/terminal controls. Optional org strings, when present, satisfy the same rule. Validation does not normalize or rewrite accepted identity text.
- Account key is exactly the validated provider identity email; no normalization changes it. Provider separation comes from Keychain service plus this account key.
- Refresh threshold is exactly five minutes: `needs_refresh(now)` is true when `now >= issued_at + expires_in - 300 seconds`; lifetimes at or below 300 seconds are refresh-eligible immediately. It is false before the boundary. Checked arithmetic prevents overflow.
- JSON representation contains only schema fields shown above; tokens necessarily live in Keychain password JSON but never in metadata, derived fields, logs, errors, snapshots, or debug output.

### Provider and store ports

- Provider adapters own protocol facts and transform only typed callback/session/credential values. The trait has no store, CLI, TUI, logging, or browser dependency.
- `AuthorizationRequest::new` accepts only a validated callback and an absolute HTTPS URL without credentials/fragment. Deterministic adapters may use an HTTPS loopback authorization URL (the browser fake parses it but performs no TLS request); production adapters additionally enforce their authoritative origin/path. It stores the URL ephemerally and exposes no unredacted Debug.
- `save_new` must not silently overwrite an existing provider+email record. `replace` must only replace an existing same-provider+same-email record and is the sole refresh rotation write. `load_all` returns only validated records for the requested provider. `delete` affects exactly one provider+email.
- Error types are actionable by category but structurally incapable of retaining arbitrary secret-derived strings or raw source errors.

## State transitions

| Operation | Pre-state | Success post-state | Failure post-state |
|---|---|---|---|
| PKCE generate | none | one valid ephemeral session | no session/fallback |
| callback bind | port unowned | listener bound to exact loopback address | no published URL; no listener |
| callback wait | bound listener | typed code after exact path/state validation; listener closed | listener closed; no code escapes |
| credential construct/decode | untrusted fields | valid provider-bound credential | no credential |
| refresh decision | valid credential + supplied clock | boolean at exact 300s boundary | no mutation |

## Must not

- Do not touch/import `main.rs`, `shell`, `quota`, `claude` harness adapter, `opencode`, `json_stream`, `mosaic`, `logging`, or any checked-in provider implementation.
- Do not add Keychain, browser-launch, provider endpoint/body, CLI dispatch, file persistence, global mutable state, or TUI behavior.
- Do not expose a public token/verifier/code accessor; do not derive `Debug` on secret-bearing types; do not store a complete authorization URL in an error.
- Do not add tests containing realistic token prefixes or raw authorization URLs. Use synthetic unique canaries and construct expected challenge from the published RFC 7636 vector.
- T02/T03/T04 must not modify `Cargo.toml`, `lib.rs`, or `oauth/mod.rs`; missing dependency/API needs are escalations to the T01/T05 integration owner, not parallel edits.

## Acceptance

```bash
cargo test -p dashboard oauth::pkce::
cargo test -p dashboard oauth::callback::
cargo test -p dashboard oauth::credential::
cargo test -p dashboard oauth::provider::
cargo check -p dashboard
```

Required focused cases: RFC 7636 S256 vector; generated syntax/independence; redacted Debug/Display canaries; exact-path and exact-state success; mismatch/missing/duplicate/error/oversize/non-GET/timeout callback failures; fixed HTML contains no canary; credential provider/identity/non-empty/overflow validation; identity label at 512 bytes accepted, 513 rejected, Unicode control rejected, optional empty org rejected; refresh boundary immediately before/at/after five minutes.

## Review Frame

**Insertion point — pending advisor.** Advisor must add the ≤90-word Review Frame after A00 contract review. It must say **As of — contract version 1**. The architect intentionally does not author it.

## Implementation gate criteria

- **Skeleton conformance** — exact file tree, public signatures, ownership transfer, and typed secret boundaries.
- **Import graph** — provider-neutral primitives do not import concrete adapters, Keychain, CLI, browser, TUI, quota, logging, or harness code.
- **No structural additions** — any public type/module or dependency beyond this skeleton is an architect escalation.
- **Behavioral contract** — callback and credential invariants, output redaction, checked time arithmetic, and closed errors are implemented and covered by the focused cases.