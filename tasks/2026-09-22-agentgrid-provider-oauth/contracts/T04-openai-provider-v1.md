# T04 — OpenAI OAuth provider adapter

**Contract version** — 1

**Context** — goal: implement OpenAI's exact authorization, form exchange/refresh, and claims-only identity labeling behind T01's provider port · who uses it: T05 orchestration and T06a feature test · scale: one interactive exchange or refresh at a time · criticality: provider protocol and non-authoritative identity labeling are release-blocking

**Authority** — delivery profile version 4; `sources/provider-oauth-authority.md` OpenAI facts; checked-in `docs/openai-oauth-flow.md` §§1–3 and 5–7. Exact facts are extracted below.

**Production reference** — existing `reqwest 0.12` and T01's `base64 0.22`; provider separation/error precedent under `crates/dashboard/src/quota/providers/` at revision `ee63fad`; sealed T01 interfaces.

**Boundaries** — owns only `crates/dashboard/src/oauth/openai.rs`. It consumes T01 and has no dependency on T02 or T03 implementation. T02/T03/T04 are parallel, non-overlapping owners; only T05 later edits declarations/config integration.

**Conventions** — no new dependency and no JWT verification claim. JWT payload decode is bounded and used only for account labels. Request/response/claim DTOs are private and secret-bearing DTOs do not derive Debug. Errors are closed categories and never retain raw values.

**Skills to read and apply** — `code-quality`, `writing-unit-tests`

**Gate** — report-only refine-loop

**Dependencies** — T01 only

## File tree

```text
crates/dashboard/src/oauth/openai.rs    # create; private DTOs/JWT decoder and unit/mock-server tests included
```

T01 already conditionally declares this file behind the internal `oauth-t04` compile seam. T05 later makes that declaration unconditional and removes the feature.

## Exact protocol constants

```text
AUTHORIZATION_ENDPOINT = https://auth.openai.com/authorize
TOKEN_ENDPOINT         = https://auth.openai.com/oauth/token
CLIENT_ID              = app_EMoamEEZ73f0CkXaXp7hrann
ISSUER                 = https://auth.openai.com/
REDIRECT_URI           = http://localhost:1455/auth/callback
BIND_ADDRESS           = 127.0.0.1:1455
SCOPES                  = openid profile email offline_access
```

Authorization query has exactly: `response_type=code`, `client_id`, `redirect_uri`, `scope`, `code_challenge`, `code_challenge_method=S256`, `state`.

Exchange body is `application/x-www-form-urlencoded` with exactly: `grant_type=authorization_code`, `code`, `redirect_uri`, `client_id`, `code_verifier`.

Refresh body is the same encoding with exactly: `grant_type=refresh_token`, `refresh_token`, `client_id`.

Required ID-token payload claims: `iss` exactly `https://auth.openai.com/`; `aud` exactly the client ID; non-empty `chatgpt_account_id`, `email`, `chatgpt_plan_type`; optional non-empty `org_id`, `org_name`.

## Import boundary

```rust
use async_trait::async_trait;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use chrono::{DateTime, Utc};
use reqwest::{Client, Url};
use serde::{Deserialize, Serialize};
use crate::oauth::{
    AccountIdentity, AuthorizationRequest, CallbackAddress, CallbackResult,
    OAuthError, OAuthProvider, PkceSession, Provider, ProviderOperation,
    StoredCredential,
};
```

No imports from `keychain`, `claude`, `main`, TUI/quota/harness/logging, filesystem, process, or environment.

## Skeleton

```rust
// crates/dashboard/src/oauth/openai.rs
#[derive(Debug, Clone)]
pub struct OpenAiOAuth { client: reqwest::Client, endpoints: OpenAiEndpoints }

impl OpenAiOAuth {
    pub fn new() -> Self;
    #[doc(hidden)]
    pub fn with_test_endpoints(client: reqwest::Client, authorization: reqwest::Url, token: reqwest::Url) -> Result<Self, OAuthError>;
    // The deterministic T06a seam changes only endpoint locations, rejects non-loopback URLs,
    // and cannot change client id, issuer/audience, redirect, scope, callback, encoding, or validation.
    async fn token_request<T: serde::Serialize + ?Sized>(&self, operation: ProviderOperation, body: &T) -> Result<TokenResponse, OAuthError>;
    fn identity_from_id_token(&self, id_token: &str) -> Result<AccountIdentity, OAuthError>;
}
impl Default for OpenAiOAuth;

#[derive(Debug, Clone)]
struct OpenAiEndpoints { authorization: reqwest::Url, token: reqwest::Url }
impl OpenAiEndpoints { fn production() -> Self; }

#[derive(Serialize)]
struct ExchangeBody<'a> { grant_type: &'static str, code: &'a str, redirect_uri: &'static str, client_id: &'static str, code_verifier: &'a str }
#[derive(Serialize)]
struct RefreshBody<'a> { grant_type: &'static str, refresh_token: &'a str, client_id: &'static str }
#[derive(Deserialize)]
struct TokenResponse { access_token: String, refresh_token: String, expires_in: u64, token_type: String, id_token: String }
#[derive(Deserialize)]
struct IdentityClaims { iss: String, aud: String, chatgpt_account_id: String, email: String, chatgpt_plan_type: String, org_id: Option<String>, org_name: Option<String> }

#[async_trait]
impl OAuthProvider for OpenAiOAuth {
    fn provider(&self) -> Provider;
    fn callback_address(&self) -> CallbackAddress;
    fn authorization_request(&self, session: PkceSession) -> Result<AuthorizationRequest, OAuthError>;
    async fn exchange_code(&self, callback: CallbackResult, session: PkceSession, issued_at: DateTime<Utc>) -> Result<StoredCredential, OAuthError>;
    async fn refresh(&self, credential: &StoredCredential, issued_at: DateTime<Utc>) -> Result<StoredCredential, OAuthError>;
}
```

## Numbered method pseudocode

### `authorization_request`

1. Clone the fixed authorization endpoint (or private test endpoint).
2. Append exactly the seven query pairs listed above through URL query encoding.
3. Reject an invalid/pre-queried/fragmented base endpoint rather than merging attacker-controlled parameters.
4. Return `AuthorizationRequest` with exact OpenAI callback and unchanged PKCE session.
5. Never log, format, cache, or attach the URL to an error.

### `token_request`

1. POST with reqwest `.form(body)`, producing `application/x-www-form-urlencoded`; do not call `.json`.
2. Require a 2xx response; discard every non-success body.
3. Deserialize a bounded success body into `TokenResponse`; require Bearer token type, non-empty access/refresh/id tokens, and positive lifetime.
4. Map errors using operation/status only.

### `identity_from_id_token`

1. Reject input above 64 KiB, leading/trailing whitespace, or anything other than exactly three non-empty dot-separated segments.
2. Base64url-decode only the payload segment without padding; reject decode failure or decoded payload above 32 KiB.
3. Deserialize claims without retaining/formatting serde errors.
4. Require exact issuer and audience constants and all required identity strings non-empty after trim. Optional org fields, if present, are non-empty.
5. Return `AccountIdentity::OpenAi`; drop decoded bytes/claims after construction.
6. Do not decode/use header or signature, fetch keys, verify signature, interpret identity as authorization, or claim authenticity. The structure/issuer/audience checks make only a provider-response account label.

### `exchange_code`

1. Consume typed callback/session and create the exact form exchange DTO; state is already validated by T01 and is not included in OpenAI's token body.
2. Request/validate tokens.
3. Decode/validate required claims from response `id_token`.
4. Construct `StoredCredential::new` with caller-supplied `issued_at`, OpenAI identity, and provider.
5. Return only a complete credential; no store mutation.

### `refresh`

1. Validate input is an OpenAI credential before network I/O.
2. Submit exact form refresh DTO and validate token response and new `id_token` claims.
3. Require new `chatgpt_account_id` and exact email equal the prior identity. A mismatch is `InvalidIdentity` and yields no replacement.
4. Permit plan and optional org labels to update from the fresh claims.
5. Construct a complete rotated credential using both response tokens and supplied `issued_at`.
6. Never mutate the input/store; T05 decides atomic replacement and failed-refresh preservation.

### HTTP/error mapping

- Transport failures: `Network { operation, status: None }`.
- Non-2xx: `Network { operation, status: Some(code) }`; never parse/return provider error text.
- Malformed/oversize/missing token success body: `InvalidTokenResponse`.
- JWT structure/base64/JSON/issuer/audience/claim/refresh-identity failures: `InvalidIdentity`.
- No raw token, segment, claim value, response body, form body, endpoint query, code, verifier, or state reaches an error/log/panic/assertion message.

## Behavioral contract

- `new/default` perform no network call and use exact production endpoints.
- Callback is exactly bind `127.0.0.1:1455`, public redirect host `localhost`, path `/auth/callback`.
- Authorization has exactly one of each named parameter and exact scope order. There is no Claude-only `code=true`.
- Exchange/refresh are form encoded, never JSON. Exchange excludes state; refresh includes no redirect/code/verifier.
- Identity comes only from the returned `id_token` payload. Required issuer/audience are structurally checked. No signature verification or authorization/security decision is represented or implied.
- Refresh is safe against account crossing: account ID and exact email must remain stable before T05 can replace the old record. Label fields may legitimately change.
- Provider code performs no callback binding/wait, browser work, persistence, stdout/stderr, refresh-threshold decision, retry, or TUI/quota integration.
- Private token/claim/body DTOs do not derive Debug. `OpenAiOAuth` may derive Debug because production endpoint URLs have no query and client has no credentials.

## State transitions

| Method | Input | Success output | Failure |
|---|---|---|---|
| authorization | fresh session | exact OpenAI request owning same session | no side effect |
| exchange | validated callback/session/time | complete credential from tokens + validated labels | no credential/store mutation |
| refresh | valid existing OpenAI credential/time | rotated tokens; stable account; fresh labels | old caller credential unchanged |

## Must not

- Do not edit/import `Cargo.toml`, `lib.rs`, `oauth/mod.rs`, `keychain.rs`, `claude.rs`, `main.rs`, TUI/quota/harness/logging modules.
- Do not add JWT/JWKS/crypto dependencies, signature-verification claims, provider discovery, retry logic, environment/global endpoint overrides, or live-network tests. The sealed `with_test_endpoints` seam accepts loopback URLs only and exists solely for deterministic T06a coverage.
- Do not accept arbitrary issuer/audience, missing required claims, a changed account ID/email on refresh, padded/standard-base64 payload shortcuts, or more/fewer than three JWT segments.
- Do not generalize with Claude JSON bodies or identity endpoint behavior.
- Do not put complete JWTs, token-shaped strings, codes, verifier, state, raw URLs, or claim payloads in committed fixtures/snapshots/errors/evidence. Generate synthetic canaries within test bodies and assert they do not escape.
- A shared API/dependency need is escalated to T01/T05; do not modify integration-owned files.

## Acceptance

```bash
cargo test -p dashboard --features oauth-t04 oauth::openai::
cargo check -p dashboard --features oauth-t04
```

Focused local mock-server tests prove: exact authorization host/path/seven decoded query pairs; exact form content type and exchange/refresh key sets; state absent from exchange; valid three-segment payload extraction; issuer/audience and required/optional claims; malformed/oversize JWT and missing/empty/wrong claims; non-2xx/transport/malformed token response; refresh token rotation; changed account ID/email rejected while plan/org updates are accepted; wrong-provider refresh rejected before HTTP; unique canaries absent from formatted errors/debug. No real endpoints/accounts.

## Review Frame

**Insertion point — pending advisor.** Advisor must add the ≤90-word Review Frame after A00 contract review. It must say **As of — contract version 1**. The architect intentionally does not author it.

## Implementation gate criteria

- **Skeleton conformance** — one file, one public adapter, private endpoint/DTO/JWT shell, exact T01 trait.
- **Import graph** — no store/CLI/product-mode or sibling adapter dependency.
- **No structural additions** — JWT verification infrastructure, public endpoint override, retries, or storage are architect escalations.
- **Behavioral contract** — exact OpenAI form protocol, claims-only trust boundary, stable-account refresh, and leak-safe failures are demonstrated.