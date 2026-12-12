# T06a — Deterministic OAuth feature verification

**Contract version** — 1

**Context** — goal: prove the complete deterministic CLI/store/provider contract across both providers, including controlled-clock refresh rotation and failure preservation · who uses it: release gate and future regression work · scale: one integration test binary, local loopback/mock servers only · criticality: release-blocking verification, especially output leaks and refresh preservation

**Authority** — delivery profile version 4 verification posture; `sources/provider-oauth-authority.md` T06a map; PLAN §§9, 9A, and 12. No real endpoint/account/credential is permitted.

**Production reference** — the gated T01–T05 public OAuth surface and existing integration-test conventions under `crates/dashboard/tests/` at revision `ee63fad`.

**Boundaries** — owns only the exact test file below. It must not edit shipping source, manifest, fixtures, existing tests, or gate evidence. T05 is already integrated before this starts.

**Conventions** — consumer-observable assertions, deterministic synthetic values generated within test functions, controlled `DateTime<Utc>`, local TCP mocks, serial execution inside one test to avoid fixed callback-port collisions. Test output must not print captured requests/stdout/stderr on failure; custom assertions report only categories/indices.

**Skills to read and apply** — `code-quality`, `writing-unit-tests`

**Gate** — report-only refine-loop

**Dependencies** — T05

## File tree

```text
crates/dashboard/tests/oauth_feature.rs    # create; this is the only owned file
```

## Public seams consumed, not changed

```rust
use dashboard::oauth::{
    execute_command, load_accounts, AccountIdentity, BrowserOpener,
    BrowserOpenError, Clock, CredentialStore, OAuthCommand, OAuthProvider,
    OAuthServices, Provider, StoreError, StoredCredential,
};
use dashboard::oauth::claude::ClaudeOAuth;
use dashboard::oauth::openai::OpenAiOAuth;
```

T03/T04 provide `#[doc(hidden)]` deterministic constructors accepting a prebuilt `reqwest::Client` and explicit loopback endpoints. The authorization URL is `https://127.0.0.1:<unused-local-port>/<provider-test-path>` with no credentials/query/fragment; the browser fake only parses it and makes no TLS request. Token/identity endpoints are `http://127.0.0.1:<mock-port>/...` for local HTTP servers. These constructors change endpoint location only; client ID, redirect URI, scope, issuer, audience, callback address/path, request encoding, and required headers remain fixed. Production `new/default` cannot read overrides from environment/config.

## Test support skeleton (inside the owned test file)

```rust
struct MemoryStore { /* Mutex map keyed by (Provider, exact email), fail-next-replace flag */ }
impl CredentialStore for MemoryStore { /* exact T01 semantics */ }

struct CallbackBrowser { /* records open count; on open, parses state and sends one loopback callback with synthetic code */ }
impl BrowserOpener for CallbackBrowser;
struct ControlledClock { /* Mutex<DateTime<Utc>>; explicit set/advance, no wall clock */ }
impl Clock for ControlledClock;


struct MockServer { /* loopback listener, bounded captured request metadata/body, queued fixed responses */ }
// Captures in memory only. Debug is redacted. Drop joins/shuts down; no fixture/snapshot writes.

struct CapturedIo { stdout: Vec<u8>, stderr: Vec<u8> }

fn assert_forbidden_absent(label: &'static str, haystack: &[u8], forbidden: &[&str]);
// On failure reports label + forbidden ordinal only, never the forbidden string or haystack.
```

A single top-level `#[tokio::test(flavor = "multi_thread", worker_threads = 2)] async fn oauth_feature_contract()` calls isolated Claude and OpenAI scenario helpers sequentially. If the existing test harness permits test-level serialism, use it without adding a dependency; otherwise the single test itself guarantees the provider fixed ports are not concurrent.

## Numbered scenario

### Shared setup

1. Mint unique synthetic canaries at runtime for access token, refresh token, rotated tokens, authorization code, account IDs, and error descriptions. Capture the generated state/challenge from the URL and verifier from the local exchange request; do not require a production test hook for PKCE values. Do not use real-looking `sk-`/JWT values and do not commit a complete authorization URL literal.
2. Start bounded local mock servers with queued provider-specific responses. Build concrete provider adapters through their deterministic endpoint constructors.
3. Build `OAuthServices` with concrete provider adapters, one shared `MemoryStore`, a `ControlledClock` fixed at `T0`, and a `CallbackBrowser` that follows only the supplied URL's state to the provider's exact callback address.
4. Never call wall-clock time in assertions.

### Claude login

1. Execute `Login(Claude)` through `execute_command`.
2. Browser fake receives one complete URL only after callback port is bindable; it sends exact `/callback?code=<canary>&state=<decoded state>`.
3. Mock server asserts exact authorization query contract, JSON exchange keys including state/verifier, and usage method/path/headers; returns synthetic token and complete identity.
4. Assert login stdout has exactly two lines: first parses as exact authorization request, second contains only allowed provider/email/org label text. stderr is empty.
5. Assert store has one Claude record under service-equivalent provider key + exact email; load returns byte-equivalent typed credential. OpenAI namespace remains empty.

### OpenAI login

1. Execute `Login(OpenAi)` sequentially; browser fake sends exact `/auth/callback`.
2. Assert exact seven authorization query pairs, form exchange content type/key set, and no exchange state field.
3. Return a runtime-built three-segment synthetic `id_token` with exact issuer/audience and required labels. Assert stored identity/plan/org and provider namespace isolation.
4. Assert the same two-line stdout policy and empty stderr.

### Ordinary reload and controlled refresh

1. Set the controlled clock to `T0 + expiry - 301s`, call `load_accounts` for each provider, and assert no refresh request and unchanged credentials.
2. Set it to exact `T0 + expiry - 300s`, queue exact provider refresh response, call `load_accounts`, and assert refresh occurs once.
3. Claude mock asserts JSON + beta header and returns both rotated tokens; identity remains old. OpenAI mock asserts form encoding and returns stable account/email with updated plan/org labels.
4. Assert `replace` occurs only after successful response validation, store now contains complete rotated record, issued time equals supplied clock, and providers/accounts remain isolated.
5. Call ordinary load again before the new threshold; assert rotated value reloads and no second refresh.

### Failed refresh preservation and re-login

1. Restore/seed a valid refresh-eligible record, configure mock non-2xx or malformed response, and call `load_accounts` at the boundary.
2. Assert result is `ReloginRequired`, `replace` was not called, and exact old typed credential still loads from store.
3. Have a fake provider return a same-provider/same-account `StoredCredential` deserialized from synthetic invalid JSON (bypassing the validating constructor); assert `ReloginRequired`, zero replace calls, and old storage unchanged.
4. Configure valid refresh but make store replace fail. Assert store error returned and old stored credential remains.
5. For OpenAI, queue valid tokens whose ID-token email/account ID differs. Assert `ReloginRequired`/invalid identity path and no replace.

### Output leak policy

1. Parse and remove only the first stdout authorization-URL line from each successful login capture.
2. Assert state and challenge occur in that parsed URL and nowhere else.
3. Assert access tokens, refresh tokens, authorization codes, verifier, state, ID token/payload, error-description canary, request bodies, and complete URL are absent from remaining stdout, all stderr, every formatted returned error, every Debug value exposed to the test, and all redacted mock/store diagnostics.
4. Do not write captures to snapshots, fixture files, temp evidence, or test failure strings.

### Logout selection

1. Seed two Claude emails; execute logout without account and assert nonzero typed failure/no deletion.
2. Execute logout with one exact email; assert only that record is deleted and success output contains provider/email only.
3. With one remaining, logout without selector removes it. Repeat one exact OpenAI account to prove cross-provider isolation.

## Preconditions/postconditions

- Preconditions: T05 final integration complete; provider callback ports are free; all network targets are loopback mock servers; no user Keychain is used because `MemoryStore` is injected.
- Success postcondition: both concrete adapters, real callback listener/parser, CLI orchestration, typed store port, ordinary reload, exact-threshold refresh, rotation, failure preservation, logout, and output policy are covered in one deterministic test binary.
- Failure postcondition: test cleans up listeners/tasks; no Keychain/file/evidence mutation and no synthetic secret dumped to assertion output.

## Must not

- Do not edit shipping source, `Cargo.toml`, any existing test, provider docs, contracts, gates, or evidence.
- Do not call production Keychain, `/usr/bin/open`, real provider endpoints, wall-clock sleeps, environment endpoint overrides, real browser, `security`, filesystem credential stores, or TUI.
- Do not duplicate provider implementation in fakes. Concrete Claude/OpenAI adapters must build/send/parse requests; only transport endpoints, store, browser callback, clock, and responses are controlled.
- Do not add a dependency, committed response fixture/JWT/raw URL, snapshots, ignored/manual tests, retry, timing tolerance, or test-only production behavior beyond the pre-sealed endpoint constructor.
- Do not assert internal field-copy/wiring when a consumer-visible request, output, stored record, or transition can be asserted.

## Acceptance

```bash
cargo test -p dashboard --test oauth_feature -- --nocapture
```

The command must use no external service/account/browser/Keychain and must pass repeatedly. `--nocapture` is intentional proof that the test itself emits no raw captures/canaries; normal harness status is the only output.

## Review Frame

**Insertion point — pending advisor.** Advisor must add the ≤90-word Review Frame after A00 contract review. It must say **As of — contract version 1**. The architect intentionally does not author it.

## Implementation gate criteria

- **Skeleton conformance** — exactly one integration test file; only sealed public seams.
- **Import graph** — no production store/browser/live endpoint; concrete provider adapters remain exercised.
- **No structural additions** — new source seam/dependency/fixture is an architect escalation.
- **Behavioral contract** — full deterministic paths, exact threshold, rotation/preservation, isolation/logout, and channel leak assertions pass without exposing canaries.