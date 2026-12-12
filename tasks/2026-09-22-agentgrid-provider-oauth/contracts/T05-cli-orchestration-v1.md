# T05 — CLI commands, refresh orchestration, and final module wiring

**Contract version** — 1

**Context** — goal: join the independently gated store and provider adapters into CLI-only login/logout plus reusable validated load/refresh, while preserving every existing startup mode · who uses it: end users, T06a deterministic feature test, T06b live smoke · scale: one local command and a few accounts · criticality: sole side-effect/order/output integration boundary

**Authority** — delivery profile version 4 supported workflows/security/output policy; `sources/provider-oauth-authority.md` CLI contract; PLAN §6, §7, §9, and task topology. The exact behavior is below.

**Production reference** — `crates/dashboard/src/main.rs` startup order and modes, `src/lib.rs` module surface, `src/oauth/mod.rs` from T01, and `Cargo.toml` at revision `ee63fad` plus gated T01–T04 outputs.

**Boundaries** — final serialized integration owner for `Cargo.toml`, `oauth/mod.rs`, `lib.rs`, and `main.rs`. T02/T03/T04 own their implementation files and must be consumed without editing. T05 removes T01's three temporary per-task compile features/cfg declarations and makes `keychain`, `claude`, and `openai` unconditional modules. This is the only merge point after the parallel fan-out.

**Conventions** — first-argument subcommand dispatch; exact existing `claude-hook` precedence; OAuth recognized before icon resolution, OpenCode pairing, listener/adapter/TUI/JSON/quota startup. Full authorization URL is deliberately written and flushed to login stdout only. Every other output is redacted. No TUI surface.

**Skills to read and apply** — `code-quality`, `writing-unit-tests`

**Gate** — report-only refine-loop

**Dependencies** — T02, T03, T04 (and their T01 base)

## File tree

```text
crates/dashboard/Cargo.toml                   # modify: remove T01-only oauth-t02/oauth-t03/oauth-t04 feature scaffolding; no dependency changes
crates/dashboard/src/oauth/mod.rs             # modify: unconditional declarations, exports, command/orchestration shell and focused tests
crates/dashboard/src/lib.rs                   # inspect/update module documentation only; retain single `pub mod oauth`, no root re-exports
crates/dashboard/src/main.rs                  # modify: exact early OAuth dispatch only
```

No T02/T03/T04 file and no `crates/dashboard/tests/` file is edited by T05.

## Final module/import graph

```rust
// oauth/mod.rs declarations — final, unconditional
pub mod callback;
pub mod claude;
pub mod credential;
pub mod keychain;
pub mod openai;
pub mod pkce;
pub mod provider;

// concrete shell imports only in oauth/mod.rs
use std::{ffi::OsString, io::Write, process::ExitCode, sync::Arc};
use chrono::{DateTime, Utc};
use crate::oauth::{
    claude::ClaudeOAuth, keychain::KeychainCredentialStore, openai::OpenAiOAuth,
    provider::{CredentialStore, OAuthError, OAuthProvider, Provider, StoreError},
};
```

- Provider-neutral T01 files remain independent of concrete modules.
- `claude.rs`/`openai.rs` never import the store; `keychain.rs` never imports providers. Only `oauth/mod.rs` composes them.
- `main.rs` imports/calls only `dashboard::oauth::run_from_env` for this feature.
- No OAuth module imports shell/quota/mosaic/json_stream/harness adapters/logging. Existing `main.rs` continues to own those paths unchanged.

## Skeleton

```rust
// crates/dashboard/src/oauth/mod.rs
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OAuthCommand {
    Login(Provider),
    Logout { provider: Provider, account: Option<String> },
}

pub fn parse_command(args: impl IntoIterator<Item = OsString>) -> Option<Result<OAuthCommand, CliParseError>>;
// None means argv is not an OAuth command and existing startup continues.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CliParseError { InvalidArguments, InvalidProvider, InvalidAccount }
impl std::fmt::Display for CliParseError; // fixed usage/category only

pub trait BrowserOpener: Send + Sync {
    fn open(&self, url: &str) -> Result<(), BrowserOpenError>;
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BrowserOpenError;

pub struct SystemBrowserOpener;
impl BrowserOpener for SystemBrowserOpener;
// macOS production: `/usr/bin/open <url>` with stdin/stdout/stderr all null; inspect exit status only so the subprocess cannot echo the URL.
pub trait Clock: Send + Sync { fn now(&self) -> DateTime<Utc>; }
pub struct SystemClock;
impl Clock for SystemClock;


pub struct OAuthServices {
    pub claude: Arc<dyn OAuthProvider>,
    pub openai: Arc<dyn OAuthProvider>,
    pub store: Arc<dyn CredentialStore>,
    pub browser: Arc<dyn BrowserOpener>,
    pub clock: Arc<dyn Clock>,
}
impl OAuthServices {
    pub fn production() -> Self;
    pub fn provider(&self, provider: Provider) -> &dyn OAuthProvider;
}

pub async fn execute_command(
    command: OAuthCommand,
    services: &OAuthServices,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) -> Result<(), OAuthError>;

pub async fn load_accounts(
    provider: Provider,
    services: &OAuthServices,
) -> Result<Vec<StoredCredential>, OAuthError>;

pub fn run_from_env() -> Option<ExitCode>;
// 1. Parse std::env::args_os; return None for every non-OAuth invocation.
// 2. For recognized syntax/platform errors, write fixed stderr and return Some(FAILURE).
// 3. On non-macOS, return unsupported before runtime/services/browser/network/listener/store construction.
// 4. On macOS, build one Tokio runtime and production services, execute, flush outputs, map result to exit code.
```

```rust
// crates/dashboard/src/main.rs — ordering backbone only
fn main() -> ExitCode {
    dashboard::logging::init();
    if is_claude_hook_command() { return dashboard::claude::command::ClaudeHookCommand::run(); }
    if let Some(exit) = dashboard::oauth::run_from_env() { return exit; }
    // Existing icon mode, runtime, OpenCode pairing, Claude listener/adapters,
    // --json/TUI/quota dispatch, shutdown, and error mapping remain byte-for-byte behaviorally unchanged.
}
```

## Command grammar

`parse_command` consumes the program name then examines the exact first argument:

- `login-claude` with no following args → `Login(Claude)`.
- `login-openai` with no following args → `Login(OpenAi)`.
- `logout claude` or `logout openai` with zero or one following UTF-8 account email → `Logout`. A supplied selector is 1–512 UTF-8 bytes and has no Unicode control character; comparison still uses the exact unnormalized string.
- Exact first arg `login-claude`, `login-openai`, or `logout` with missing/extra/non-UTF-8/empty/oversize/control-bearing account input → `Some(Err(...))`; it is recognized and must not fall through to TUI.
- Anything else, including existing `--json`, icon flags, ordinary empty argv, and the already-preempted `claude-hook`, → `None`.
- Provider spellings are lowercase exact `claude|openai`; no aliases, case folding, prefix matching, or TUI option.

## Numbered orchestration pseudocode

### Login

1. On non-macOS, fail before constructing services/runtime and before Keychain, browser, listener, entropy, URL, or HTTP work.
2. Select the concrete adapter and confirm `provider.provider()` matches the command.
3. Call `BoundCallback::bind(provider.callback_address())`; binding must succeed before session/request construction or output.
4. Generate one PKCE session and call `authorization_request`, retaining its session.
5. Write exactly the complete URL plus one newline to stdout and flush. This is the only permitted raw-URL output.
6. Call `browser.open(url)`. If it fails, write a fixed warning to stderr (no URL) and continue waiting because stdout permits manual navigation.
7. Wait up to exactly 120 seconds for callback; validate through T01.
8. Read `services.clock.now()` immediately before the exchange and pass that controlled local issuance timestamp to provider `exchange_code`; the provider performs response validation before constructing the credential.
9. Call `store.save_new`. Duplicate account is an actionable failure and does not overwrite the old record.
10. Immediately call `store.load_all(provider)` and require the just-saved exact account appears once and equals the validated saved credential; a mismatch/read failure is a login failure (the item remains for explicit logout/inspection; do not delete a possibly durable credential on an uncertain read).
11. Write one redacted success line containing provider name, email, and optional plan/org labels; no IDs, expiry, token, code, verifier, state, or URL. Flush and return success.

### Logout

1. Load all records for exact provider.
2. With explicit account: require exactly one exact case-sensitive account-key match; otherwise `AccountNotFound`.
3. Without account: zero → `AccountNotFound`; one → select it; more than one → `AccountSelectorRequired` with no deletion.
4. Delete exact provider+account.
5. Write one success line with provider and email only; flush. Never print credential/identity IDs/plan/org.

### `load_accounts`

1. Load a complete validated provider snapshot from the store, then read `services.clock.now()` once for the whole load decision.
2. For each credential in deterministic account order, if not refresh-eligible at that supplied clock value, include it unchanged.
3. If eligible, call exact provider `refresh(credential, now)`.
4. Call `fresh.validate()` and require returned provider and exact account key equal the old record. Validation failure or mismatch maps to `ReloginRequired` and must not call the store.
5. Call `store.replace` for the exact key only after step 4 succeeds.
6. Include the fresh credential only after replace succeeds.
7. On refresh failure or unusable/mismatched replacement, return `ReloginRequired` without calling replace; the current account's good stored credential remains. Earlier accounts already replaced successfully remain valid; there is no cross-account transaction.
8. On store replace failure, return the store error; never claim the fresh value persisted.

## Behavioral contract

## Output/error contract

- Login stdout sequence: raw authorization URL line, then (only after durable save/reload) redacted success line. URL is not repeated.
- Logout stdout: one redacted success line only. `load_accounts` writes nothing.
- stderr: fixed usage, unsupported-platform, browser-warning, or category-safe `OAuthError` display. It never includes URL, callback target, provider error description, arbitrary account input, token/code/verifier/state, response body, Keychain data, or IDs.
- Access token, refresh token, authorization code, verifier never appear on any output channel. State/challenge may appear only within the one live authorization URL stdout line. No OAuth value is sent to `tracing` or debug logging.
- Cancellation/denial, callback malformed/path/state, timeout, exchange, identity, storage, duplicate, and selector failures return nonzero. Browser launch failure alone is a warning and login remains usable from printed URL.
- A stdout write/flush failure terminates with nonzero before later side effects where possible: URL write failure occurs before browser/wait; success-line failure happens after successful persistence and is reported only as a fixed output failure.

## Platform and existing-mode behavior

- macOS production services use `ClaudeOAuth`, `OpenAiOAuth`, `KeychainCredentialStore`, and `/usr/bin/open`.
- Non-macOS recognizes valid/invalid OAuth command forms and returns actionable nonzero unsupported/usage errors before browser/network work. Normal non-OAuth dashboard modes compile and follow existing paths.
- Exact `claude-hook` first argument retains highest precedence and semantics. OAuth commands cannot initialize icon mode, pair OpenCode, bind the existing Claude harness socket, spawn adapters/quota, enter terminal mode, or emit JSON stream records.
- Empty/normal TUI, `--json`, icon flags, hook helper, quota, adapters, shutdown, and logging behavior are unchanged. `lib.rs` exposes the `oauth` module but adds no crate-root OAuth re-exports.

## State transitions

| Operation | Pre-state | Success post-state | Failure post-state |
|---|---|---|---|
| login before bind | no listener, no URL published | exact loopback listener exists | no URL/browser/network/store side effect |
| login callback/exchange | URL published once, ephemeral listener/session live | complete credential ready for `save_new` | listener/session dropped; store unchanged |
| login save/reload | account absent | one durable exact account verified by ordinary reload | duplicate/failed save preserves prior state; uncertain reload never deletes |
| logout ambiguous | multiple accounts, no selector | not applicable | no deletion; selector required |
| logout selected | one exact selected record | only selected record absent | all records unchanged |
| ordinary load | validated stored records before threshold | unchanged returned records; no provider/store write | no mutation |
| eligible refresh | one valid old record | validated fresh record atomically replaces exact old key | old stored record remains; re-login or store error returned |

## Must not

- Do not edit T01 primitive bodies, T02 store, T03 Claude, T04 OpenAI, any tests directory (T06a owns it), TUI/shell/quota/adapters/json DTOs/logging, or provider docs.
- Do not add clap, browser, storage, HTTP, JWT, or runtime dependencies. Use `/usr/bin/open` directly on macOS and existing Tokio.
- Do not add login flags, account list command, logout-all, TUI entry, config, retries, device flow, background refresh, concurrent login, or file/memory fallback.
- Do not log/snapshot/fixture the complete URL or any secret. Do not treat browser open failure as fatal after URL publication.
- Do not silently replace a duplicate login account, auto-select among multiple logout accounts, normalize emails, delete on uncertain post-save reload, or replace a credential after failed refresh.
- Do not leave the temporary T01 per-task Cargo features/cfg declarations in final source.

## Acceptance

```bash
cargo test -p dashboard oauth::tests
cargo test -p dashboard --test json_stream_cli
cargo test -p dashboard --test claude_runtime
cargo check -p dashboard
# If installed:
cargo check -p dashboard --target x86_64-unknown-linux-gnu
```

Focused in-module tests use fake provider/store/browser/writers and prove: grammar/fallthrough; bind-before-URL/browser/exchange/save order; URL write+flush before browser; browser failure continues; exact 120-second timeout path; save then ordinary reload; duplicate preservation; logout zero/one/many/explicit exactness; non-expiring load no HTTP/write; exact-threshold refresh+atomic replace; refresh failure/mismatched account/replace failure preservation; forbidden canaries absent except URL canaries only in login stdout; existing command modes return `None`. Non-macOS proof may be target check plus cfg-scoped unit assertion; missing target is recorded, not hidden.

## Review Frame

**Insertion point — pending advisor.** Advisor must add the ≤90-word Review Frame after A00 contract review. It must say **As of — contract version 1**. The architect intentionally does not author it.

## Implementation gate criteria

- **Skeleton conformance** — final module graph and only four integration files; T02–T04 implementations unchanged.
- **Import graph** — composition only in `oauth/mod.rs`; existing product modes do not learn provider/store internals.
- **No structural additions** — any new command/UI/background service/dependency is an architect escalation.
- **Behavioral contract** — platform short-circuit, bind/publish order, exact outputs, reload/refresh/preservation, and existing-mode regression proof all pass.