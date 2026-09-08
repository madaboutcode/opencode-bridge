//! `ClaudeProvider` — Claude Code's own login, read (never refreshed) from
//! the same two sources Claude Code's own CLI uses. Task:
//! `tasks/2026-09-06-dashboard-native-quota/contracts/T02-claude-provider.md`;
//! design: `tasks/2026-09-06-dashboard-native-quota.design.md` §6's
//! `ClaudeProvider` section. Ported from
//! `~/ws/OpenQuota/src-tauri/src/providers/claude/{auth.rs,client.rs,mapper.rs}`
//! — trimmed to what a read-only, non-refreshing, single-account provider
//! needs: no CLI-refresh shellout (R5 forbids any refresh call this crate
//! makes — see `provider.rs`'s own doc comment), no multi-account
//! discovery, no rate-limit/last-good caching (the scheduler owns backoff
//! and retry, not the provider — design §6's Provider contract).

mod credentials;
mod mapper;

use std::path::PathBuf;

use async_trait::async_trait;
use chrono::{DateTime, Utc};

use crate::quota::provider::{
    CredentialState, DiscoverError, DiscoveredAccount, FailureCause, FetchError, ParseError,
    Provider, QuotaSnapshot, RawResponse,
};

const PROVIDER_ID: &str = "claude";
const DEFAULT_API_BASE: &str = "https://api.anthropic.com";
const USAGE_PATH: &str = "/api/oauth/usage";

/// Claude Code's usage endpoint headers, matched to the installed Claude
/// Code CLI's own `/api/oauth/usage` request (verified against the 2.1.260
/// binary): OAuth Bearer auth, `anthropic-version`, a `claude-code/<ver>
/// (external, cli)` User-Agent, and a JSON `Content-Type`. No
/// `anthropic-beta` — that beta pairs only with the `/v1/oauth/token`
/// exchange POST, not this usage GET (sending it here was extraneous).
/// `USER_AGENT`'s version is a current-ish literal; keep it roughly
/// tracking the installed CLI (the real client derives it at runtime).
const ANTHROPIC_VERSION: &str = "2023-06-01";
const USER_AGENT: &str = "claude-code/2.1.260 (external, cli)";

pub struct ClaudeProvider {
    config_dir: PathBuf,
    check_keychain: bool,
    api_base: String,
    http: reqwest::Client,
}

/// The HTTP client for the usage fetch, with the same connect/read
/// timeouts the sibling providers use (`codex`/`opencode`) — a bare
/// `reqwest::Client::new()` had no timeout, so one hung usage request could
/// stall the account indefinitely with no visible symptom.
fn http_client() -> reqwest::Client {
    reqwest::Client::builder()
        .connect_timeout(std::time::Duration::from_secs(8))
        .timeout(std::time::Duration::from_secs(15))
        .build()
        .expect("static reqwest client config is always valid")
}

impl ClaudeProvider {
    pub fn new() -> Self {
        Self {
            config_dir: credentials::claude_config_dir(),
            check_keychain: true,
            api_base: DEFAULT_API_BASE.to_string(),
            http: http_client(),
        }
    }

    /// Test-only: pins `config_dir` and skips the real macOS Keychain read.
    /// See `credentials::discover`'s own doc comment for why — a discovery
    /// test must not depend on, or trigger a permission prompt for,
    /// whatever Claude Code account happens to be logged in on the machine
    /// running the test.
    #[cfg(test)]
    fn with_config_dir_for_test(config_dir: PathBuf) -> Self {
        Self {
            config_dir,
            check_keychain: false,
            api_base: DEFAULT_API_BASE.to_string(),
            http: http_client(),
        }
    }

    #[cfg(test)]
    fn with_api_base_for_test(mut self, api_base: String) -> Self {
        self.api_base = api_base;
        self
    }
}

impl Default for ClaudeProvider {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl Provider for ClaudeProvider {
    fn provider_id(&self) -> &'static str {
        PROVIDER_ID
    }

    fn discover(&self) -> Result<Vec<DiscoveredAccount>, DiscoverError> {
        credentials::discover(&self.config_dir, self.check_keychain)
    }

    async fn fetch(&self, account: &DiscoveredAccount) -> Result<RawResponse, FetchError> {
        let CredentialState::Usable(credential) = &account.credential else {
            // The scheduler contract (T05) never calls `fetch()` for an
            // `Unusable` account — this is a defensive, non-panicking
            // fallback for a caller that doesn't honor that contract, not
            // a path this provider expects to take in practice.
            return Err(FetchError::Failed(FailureCause::Transport(
                "account has no usable credential".to_string(),
            )));
        };

        let url = format!("{}{USAGE_PATH}", self.api_base);
        let response = self
            .http
            .get(&url)
            .bearer_auth(credential.token().expose_secret())
            .header("anthropic-version", ANTHROPIC_VERSION)
            .header("User-Agent", USER_AGENT)
            .header("Content-Type", "application/json")
            .send()
            .await
            .map_err(|error| FetchError::Failed(FailureCause::Transport(error.to_string())))?;

        let status = response.status().as_u16();
        let body = response
            .text()
            .await
            .map_err(|error| FetchError::Failed(FailureCause::Transport(error.to_string())))?;

        match status {
            401 | 403 => Err(FetchError::TokenExpired),
            429 => Err(FetchError::RateLimited),
            200..=299 => Ok(RawResponse { status, body }),
            other => Err(FetchError::Failed(FailureCause::Transport(format!(
                "HTTP {other}"
            )))),
        }
    }

    fn parse(
        &self,
        response: &RawResponse,
        _now: DateTime<Utc>,
    ) -> Result<QuotaSnapshot, ParseError> {
        mapper::parse(response)
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::TcpListener;

    use super::*;
    use crate::quota::provider::{BearerToken, Credential, UnusableReason};

    fn usable_account(token: &str) -> DiscoveredAccount {
        DiscoveredAccount {
            account_key: "default".to_string(),
            label: None,
            credential: CredentialState::Usable(Credential::new(
                BearerToken::new(token.to_string()),
                None,
            )),
        }
    }

    /// Starts a one-shot raw TCP responder on an ephemeral port and
    /// returns its base URL — same shape OpenQuota's own
    /// `claude/mod.rs`/`client.rs` tests use for a fake usage endpoint,
    /// without pulling in a test-HTTP-server dependency this crate doesn't
    /// otherwise need.
    fn serve_once(status_line: &str, body: &str) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let status_line = status_line.to_string();
        let body = body.to_string();
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buffer = [0_u8; 4096];
            let _ = stream.read(&mut buffer).unwrap();
            write!(
                stream,
                "{status_line}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
            .unwrap();
        });
        format!("http://{addr}")
    }

    #[tokio::test]
    async fn a_401_response_maps_to_token_expired() {
        let base = serve_once("HTTP/1.1 401 Unauthorized", "");
        let provider = ClaudeProvider::with_config_dir_for_test(std::env::temp_dir())
            .with_api_base_for_test(base);

        let error = provider.fetch(&usable_account("token")).await.unwrap_err();
        assert!(matches!(error, FetchError::TokenExpired));
    }

    #[tokio::test]
    async fn a_403_response_also_maps_to_token_expired() {
        let base = serve_once("HTTP/1.1 403 Forbidden", "");
        let provider = ClaudeProvider::with_config_dir_for_test(std::env::temp_dir())
            .with_api_base_for_test(base);

        let error = provider.fetch(&usable_account("token")).await.unwrap_err();
        assert!(matches!(error, FetchError::TokenExpired));
    }

    #[tokio::test]
    async fn a_429_response_maps_to_rate_limited() {
        let base = serve_once("HTTP/1.1 429 Too Many Requests", "");
        let provider = ClaudeProvider::with_config_dir_for_test(std::env::temp_dir())
            .with_api_base_for_test(base);

        let error = provider.fetch(&usable_account("token")).await.unwrap_err();
        assert!(matches!(error, FetchError::RateLimited));
    }

    #[tokio::test]
    async fn a_successful_response_is_returned_as_raw_bytes_for_parse_to_handle() {
        let body = r#"{"five_hour":{"utilization":1}}"#;
        let base = serve_once("HTTP/1.1 200 OK", body);
        let provider = ClaudeProvider::with_config_dir_for_test(std::env::temp_dir())
            .with_api_base_for_test(base);

        let response = provider.fetch(&usable_account("token")).await.unwrap();
        assert_eq!(response.status, 200);
        assert_eq!(response.body, body);
    }

    #[tokio::test]
    async fn an_unusable_account_never_reaches_the_network() {
        let provider = ClaudeProvider::with_config_dir_for_test(std::env::temp_dir());
        let account = DiscoveredAccount {
            account_key: "default".to_string(),
            label: None,
            credential: CredentialState::Unusable(UnusableReason::EmptyValue),
        };

        let error = provider.fetch(&account).await.unwrap_err();
        assert!(matches!(error, FetchError::Failed(_)));
    }
}
