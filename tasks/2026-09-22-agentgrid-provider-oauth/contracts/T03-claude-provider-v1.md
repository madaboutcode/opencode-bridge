# T03 — Claude OAuth provider adapter

**Contract version** — 1

**Context** — goal: implement Claude's exact authorization, JSON exchange/refresh, and authenticated usage-identity protocol behind T01's provider port · who uses it: T05 orchestration and T06a feature test · scale: one interactive exchange or refresh at a time · criticality: provider protocol and identity/account binding are release-blocking

**Authority** — delivery profile version 4; `sources/provider-oauth-authority.md` Claude facts; checked-in `docs/anthropic-oauth-flow.md` §§1–3, 7–9. The exact facts are extracted below; the implementer need not consult those sources.

**Production reference** — `reqwest 0.12` async/rustls/JSON dependency and provider separation patterns in `crates/dashboard/src/quota/providers/` at revision `ee63fad`; sealed T01 interfaces.

**Boundaries** — owns only `crates/dashboard/src/oauth/claude.rs`. It consumes T01 and has no dependency on T02 implementation. It must not edit shared integration/config files. T02/T03/T04 ownership is intentionally non-overlapping; T05 later declares this module and constructs it.

**Conventions** — use existing `reqwest::Client`; no new dependency. Request/response DTOs are private. Deserialization and HTTP errors collapse to closed `OAuthError` categories without body, URL, provider description, token, code, state, or verifier. No retries.

**Skills to read and apply** — `code-quality`, `writing-unit-tests`

**Gate** — report-only refine-loop

**Dependencies** — T01 only

## File tree

```text
crates/dashboard/src/oauth/claude.rs    # create; private DTOs and unit/mock-server tests included
```

T01 already conditionally declares this file behind the internal `oauth-t03` compile seam. T05 later makes that declaration unconditional and removes the feature.

## Exact protocol constants

```text
AUTHORIZATION_ENDPOINT = https://claude.ai/oauth/authorize
TOKEN_ENDPOINT         = https://api.anthropic.com/v1/oauth/token
IDENTITY_ENDPOINT      = https://api.anthropic.com/api/oauth/usage
CLIENT_ID              = 9d1c250a-e61b-44d9-88ed-5944d1962f5e
REDIRECT_URI           = http://localhost:54545/callback
BIND_ADDRESS           = 127.0.0.1:54545
SCOPES (one space-separated value, exact order):
org:create_api_key user:profile user:inference user:sessions:claude_code user:mcp_servers user:file_upload
```

Authorization query has exactly: `response_type=code`, `client_id`, `redirect_uri`, `scope`, `code_challenge`, `code_challenge_method=S256`, `state`, and Claude-only `code=true`.

Exchange body is JSON with exactly: `grant_type="authorization_code"`, `client_id`, `code`, `redirect_uri`, `code_verifier`, `state`.

Refresh body is JSON with exactly: `grant_type="refresh_token"`, `client_id`, `refresh_token`; header `anthropic-beta: oauth-2025-04-20` is mandatory.

Identity is `GET` with headers: `Authorization: Bearer <access_token>`, `anthropic-version: 2023-06-01`, `User-Agent: claude-code/2.1.260 (external, cli)`.

## Import boundary

```rust
use async_trait::async_trait;
use chrono::{DateTime, Utc};
use reqwest::{Client, StatusCode, Url};
use serde::{Deserialize, Serialize};
use crate::oauth::{
    AccountIdentity, AuthorizationRequest, CallbackAddress, CallbackResult,
    OAuthError, OAuthProvider, PkceSession, Provider, ProviderOperation,
    StoredCredential,
};
```

No imports from `keychain`, `openai`, `main`, `shell`, `quota`, harness adapters, `logging`, filesystem, process, or environment.

## Skeleton

```rust
// crates/dashboard/src/oauth/claude.rs
#[derive(Debug, Clone)]
pub struct ClaudeOAuth { client: reqwest::Client, endpoints: ClaudeEndpoints }

impl ClaudeOAuth {
    pub fn new() -> Self;
    #[doc(hidden)]
    pub fn with_test_endpoints(client: reqwest::Client, authorization: reqwest::Url, token: reqwest::Url, identity: reqwest::Url) -> Result<Self, OAuthError>;
    // The deterministic T06a seam changes only endpoint locations, rejects non-loopback URLs,
    // and cannot change client id, redirect, scope, callback, encoding, headers, or validation.
    async fn token_request<T: serde::Serialize>(&self, operation: ProviderOperation, body: &T, beta_header: bool) -> Result<TokenResponse, OAuthError>;
    async fn fetch_identity(&self, access_token: &str) -> Result<AccountIdentity, OAuthError>;
}
impl Default for ClaudeOAuth;

#[derive(Debug, Clone)]
struct ClaudeEndpoints { authorization: reqwest::Url, token: reqwest::Url, identity: reqwest::Url }
impl ClaudeEndpoints { fn production() -> Self; }

#[derive(Serialize)]
struct ExchangeBody<'a> { grant_type: &'static str, client_id: &'static str, code: &'a str, redirect_uri: &'static str, code_verifier: &'a str, state: &'a str }
#[derive(Serialize)]
struct RefreshBody<'a> { grant_type: &'static str, client_id: &'static str, refresh_token: &'a str }
#[derive(Deserialize)]
struct TokenResponse { access_token: String, refresh_token: String, expires_in: u64, token_type: String }
#[derive(Deserialize)]
struct UsageResponse { account_id: String, org_id: String, org_name: String, user: UsageUser }
#[derive(Deserialize)]
struct UsageUser { id: String, email: String, name: String }

#[async_trait]
impl OAuthProvider for ClaudeOAuth {
    fn provider(&self) -> Provider;
    fn callback_address(&self) -> CallbackAddress;
    fn authorization_request(&self, session: PkceSession) -> Result<AuthorizationRequest, OAuthError>;
    async fn exchange_code(&self, callback: CallbackResult, session: PkceSession, issued_at: DateTime<Utc>) -> Result<StoredCredential, OAuthError>;
    async fn refresh(&self, credential: &StoredCredential, issued_at: DateTime<Utc>) -> Result<StoredCredential, OAuthError>;
}
```

## Numbered method pseudocode

### `authorization_request`

1. Clone the configured authorization endpoint: production `new/default` is exactly the authoritative Claude origin/path; `with_test_endpoints` has already accepted only an HTTPS loopback URL with no credentials/query/fragment.
2. Append exactly the eight query pairs listed above using URL query encoding; take challenge/state only through T01 accessors.
3. Reject a base URL with credentials, existing query, or fragment. Production construction additionally rejects any origin/path other than the exact authority; the deterministic seam intentionally preserves its validated HTTPS loopback origin/path.
4. Return `AuthorizationRequest` carrying the complete ephemeral URL, exact Claude callback address, and the unchanged session.
5. Do not log, format, cache, or put the URL in an error.

### `exchange_code`

1. Consume the typed callback code and PKCE session; construct the exact JSON exchange DTO.
2. POST the JSON body to the token endpoint. Require a 2xx status, syntactically valid DTO, `token_type` ASCII-case-insensitively equal to `Bearer`, non-empty access/refresh tokens, and `expires_in > 0`.
3. With the returned access token, issue the exact identity GET and required headers.
4. Require non-empty `account_id`, `org_id`, `org_name`, `user.id`, `user.email`, and `user.name` after trimming.
5. Construct `AccountIdentity::Claude`, then `StoredCredential::new` using the caller-supplied `issued_at` and provider Claude.
6. Return only after both exchanges and all validation succeed; otherwise drop transient DTOs and return a closed category.

### `refresh`

1. Require input provider and identity variant are Claude by calling credential validation; a mismatch is `CredentialInvalid` before HTTP.
2. POST the exact JSON refresh DTO with mandatory beta header.
3. Apply the same token response validation as exchange.
4. Preserve the complete previously validated Claude identity unchanged; do not call usage identity during refresh.
5. Construct and return a new `StoredCredential` with both response tokens, response lifetime, supplied `issued_at`, and old identity.
6. Never mutate the input/store. Any failure returns no replacement; T05 owns preservation/re-login behavior.

### HTTP/error mapping

1. Transport/send failures map to `Network { operation, status: None }`.
2. Non-2xx responses map to `Network { operation, status: Some(code) }`; body is neither parsed nor retained.
3. Success-body JSON/schema/semantic failures map to `InvalidTokenResponse` or `InvalidIdentity` as appropriate; discard `serde_json::Error` text because it can contain an offending value.
4. No provider response text, request URL, request body, header value, token, code, verifier, or state enters `Display`, `Debug`, logs, panic strings, or assertions.

## Behavioral contract

- `new/default` create a reusable HTTP client and fixed production endpoints with no network call.
- `callback_address` is exactly loopback `127.0.0.1`, public host `localhost`, port `54545`, path `/callback`.
- URL construction preserves exact scope order and Claude's `code=true`; parameter order is not semantically required, but there is exactly one of each named parameter and no extra parameter.
- Listener binding/order is not this adapter's side effect; T05 must bind `callback_address` before calling/publishing `authorization_request`.
- Token exchange uses JSON, including state in its body. Refresh uses JSON and the beta header. Neither uses form encoding.
- Identity comes only from the usage endpoint, never token response/JWT inference. All six required facts are stored: `account_id`, `org_id`, `org_name`, `user_id`, `user_email`, `user_name`.
- A token response is not a credential until identity succeeds. If identity fails, no partial credential/store write is possible.
- Refresh rotation returns both new tokens as one new credential and preserves identity. Provider code performs no storage write, delete, retry, browser work, callback wait, stdout/stderr output, or refresh eligibility decision.
- Secret-bearing private DTOs must not derive `Debug`. `ClaudeOAuth` may derive Debug because it contains only client/endpoints; production endpoint URLs have no query.

## State transitions

| Method | Input | Success output | Failure |
|---|---|---|---|
| authorization | fresh PKCE session | request owns same session and exact URL/callback | no side effect |
| exchange | validated callback + session + time | complete Claude credential after token + identity | no credential/store mutation |
| refresh | valid Claude credential + time | complete rotated credential, old identity | caller's credential unchanged |

## Must not

- Do not edit/import `Cargo.toml`, `lib.rs`, `oauth/mod.rs`, `keychain.rs`, `openai.rs`, `main.rs`, TUI/quota/harness modules, or external provider documents.
- Do not use T02 store APIs, filesystem/env/process APIs, browser opening, listener binding, retries, environment/global endpoint overrides, or live-network tests. The sealed `with_test_endpoints` seam accepts loopback URLs only and exists solely for deterministic T06a coverage.
- Do not generalize request encoding with OpenAI; Claude exchange/refresh stay JSON.
- Do not infer identity from token shapes or persist usage/quota payloads beyond the six identity fields.
- Do not include tokens/codes/verifier/state/raw URL in fixtures, snapshots, errors, tracing, debug formatting, or durable evidence. Synthetic canaries may be generated inside test bodies only and must be asserted absent from all formatted errors.
- A needed shared API/dependency change is an escalation to T01/T05, not a parallel edit.

## Acceptance

```bash
cargo test -p dashboard --features oauth-t03 oauth::claude::
cargo check -p dashboard --features oauth-t03
```

Focused tests use a local mock TCP server through the private endpoint constructor and prove: exact authorization host/path/eight decoded query pairs; exact JSON exchange keys including state; exact JSON refresh keys plus beta header; identity method/path/three headers; all six identity fields; non-2xx/transport/malformed/missing/empty/wrong-token-type errors; identity failure after token success; rotated refresh tokens and preserved identity; wrong-provider refresh rejected before HTTP; unique canaries absent from every formatted success/error/debug surface. No real endpoints/accounts.

## Review Frame

**Insertion point — pending advisor.** Advisor must add the ≤90-word Review Frame after A00 contract review. It must say **As of — contract version 1**. The architect intentionally does not author it.

## Implementation gate criteria

- **Skeleton conformance** — one file, one public adapter, private endpoint/DTO shell, exact T01 trait.
- **Import graph** — no store/CLI/product-mode or sibling adapter dependency.
- **No structural additions** — public endpoint configurability, retries, identity alternatives, or storage are architect escalations.
- **Behavioral contract** — exact Claude URL/body/header/identity facts, two-leg success requirement, refresh rotation, and leak-safe failures are demonstrated.