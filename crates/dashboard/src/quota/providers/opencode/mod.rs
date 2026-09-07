//! `OpenCodeGoProvider` — quota polling for opencode's own "Zen Go" usage
//! plan (`https://opencode.ai/zen/go/v1/usage`), a single-account
//! provider whose credential is a static API key read from `auth.json`
//! via [`credentials`] (shared with T04's `CodexProvider`). Task:
//! `tasks/2026-09-06-dashboard-native-quota/contracts/T03-opencode-shared-and-go.md`;
//! design: `tasks/2026-09-06-dashboard-native-quota.design.md` §6's
//! `OpenCodeGoProvider` section. Ported from
//! `~/ws/OpenQuota/src-tauri/src/providers/opencode/{client.rs,mapper.rs}`.

pub(crate) mod credentials;
mod mapper;

use std::path::PathBuf;
use std::time::Duration;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde_json::Value;

use crate::quota::provider::{
    CredentialState, DiscoverError, DiscoveredAccount, FailureCause, FetchError, ParseError,
    Provider, QuotaSnapshot, RawResponse,
};

const PROVIDER_ID: &str = "opencode-go";
const USAGE_URL: &str = "https://opencode.ai/zen/go/v1/usage";

pub struct OpenCodeGoProvider {
    data_dir: PathBuf,
    http: reqwest::Client,
}

impl OpenCodeGoProvider {
    pub fn new() -> Self {
        Self {
            data_dir: credentials::data_directory(),
            http: reqwest::Client::builder()
                .connect_timeout(Duration::from_secs(8))
                .timeout(Duration::from_secs(15))
                .build()
                .expect("static reqwest client config is always valid"),
        }
    }

    /// Test-only: pins `data_dir` so discovery tests never touch whatever
    /// opencode installation happens to exist on the machine running the
    /// tests (same reasoning as `ClaudeProvider::with_config_dir_for_test`).
    #[cfg(test)]
    fn with_data_dir_for_test(data_dir: PathBuf) -> Self {
        Self {
            data_dir,
            http: reqwest::Client::new(),
        }
    }

    #[cfg(test)]
    fn with_usage_url_for_test(self, usage_url: String) -> TestProvider {
        TestProvider {
            inner: self,
            usage_url,
        }
    }
}

impl Default for OpenCodeGoProvider {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl Provider for OpenCodeGoProvider {
    fn provider_id(&self) -> &'static str {
        PROVIDER_ID
    }

    fn discover(&self) -> Result<Vec<DiscoveredAccount>, DiscoverError> {
        Ok(credentials::discover(&self.data_dir)?
            .into_iter()
            .filter(|row| row.kind == credentials::KIND_OPENCODE_GO)
            .map(|row| row.account)
            .collect())
    }

    async fn fetch(&self, account: &DiscoveredAccount) -> Result<RawResponse, FetchError> {
        fetch_from(&self.http, USAGE_URL, account).await
    }

    fn parse(
        &self,
        response: &RawResponse,
        _now: DateTime<Utc>,
    ) -> Result<QuotaSnapshot, ParseError> {
        mapper::parse(response)
    }
}

/// Test-only wrapper that points `fetch()` at a fake local server instead
/// of the real `USAGE_URL` — mirrors `ClaudeProvider`'s
/// `with_api_base_for_test`, factored as a wrapper here (rather than a
/// mutable field on `OpenCodeGoProvider` itself) since `USAGE_URL` is a
/// `const`, not a struct field, elsewhere in this provider.
#[cfg(test)]
struct TestProvider {
    inner: OpenCodeGoProvider,
    usage_url: String,
}

#[cfg(test)]
#[async_trait]
impl Provider for TestProvider {
    fn provider_id(&self) -> &'static str {
        self.inner.provider_id()
    }

    fn discover(&self) -> Result<Vec<DiscoveredAccount>, DiscoverError> {
        self.inner.discover()
    }

    async fn fetch(&self, account: &DiscoveredAccount) -> Result<RawResponse, FetchError> {
        fetch_from(&self.inner.http, &self.usage_url, account).await
    }

    fn parse(
        &self,
        response: &RawResponse,
        now: DateTime<Utc>,
    ) -> Result<QuotaSnapshot, ParseError> {
        self.inner.parse(response, now)
    }
}

/// `fetch()`'s real body, shared by the production impl and the
/// test-only `TestProvider` above so a fake-server test exercises the
/// exact same status-code classification production runs.
///
/// **401 → `CredentialDead`, not `TokenExpired`** (T03 contract, design
/// §6): OpenCode Go's credential is a static API key with no refresh
/// path — re-discovery reads the byte-identical key from `auth.json`
/// every cycle, so the normal `Paused` → `Active` resume rule can never
/// fire for it.
async fn fetch_from(
    http: &reqwest::Client,
    usage_url: &str,
    account: &DiscoveredAccount,
) -> Result<RawResponse, FetchError> {
    let CredentialState::Usable(credential) = &account.credential else {
        // The scheduler contract (T05) never calls `fetch()` for an
        // `Unusable` account — defensive, non-panicking fallback for a
        // caller that doesn't honor that contract, not a path this
        // provider expects to take in practice (same convention
        // `ClaudeProvider::fetch` uses for the identical case).
        return Err(FetchError::CredentialDead);
    };

    let response = http
        .get(usage_url)
        .bearer_auth(credential.token().expose_secret())
        .header("Accept", "application/json")
        .send()
        .await
        .map_err(|error| FetchError::Failed(FailureCause::Transport(error.to_string())))?;

    let status = response.status().as_u16();
    let body = response
        .text()
        .await
        .map_err(|error| FetchError::Failed(FailureCause::Transport(error.to_string())))?;

    match status {
        200..=299 => Ok(RawResponse { status, body }),
        401 => Err(FetchError::CredentialDead),
        403 if is_entitlement_error(&body) => Err(FetchError::EntitlementMissing),
        429 => Err(FetchError::RateLimited),
        other => Err(FetchError::Failed(FailureCause::Transport(format!(
            "HTTP {other}"
        )))),
    }
}

/// Matches OpenQuota's own `mapper.rs`: a 403 whose body is
/// `{"error":{"type":"EntitlementError"}}` means the credential is valid
/// but the account lacks the Go plan entitlement — distinct from a plain
/// 403 (credential rejected outright). Only ever inspects the body to
/// compare against this one literal; never stores or surfaces the body
/// itself.
fn is_entitlement_error(body: &str) -> bool {
    serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|value| {
            value
                .pointer("/error/type")
                .and_then(Value::as_str)
                .map(|kind| kind == "EntitlementError")
        })
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::TcpListener;

    use super::*;
    use crate::quota::provider::{BearerToken, Credential, UnusableReason};

    fn usable_account() -> DiscoveredAccount {
        DiscoveredAccount {
            account_key: "opencode-go".to_string(),
            label: None,
            credential: CredentialState::Usable(Credential::new(
                BearerToken::new("go-key".to_string()),
                None,
            )),
        }
    }

    /// Same one-shot raw TCP responder `ClaudeProvider`'s own tests use —
    /// no test-HTTP-server dependency this crate doesn't otherwise need.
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

    fn test_provider(usage_url: String) -> TestProvider {
        OpenCodeGoProvider::with_data_dir_for_test(std::env::temp_dir())
            .with_usage_url_for_test(usage_url)
    }

    #[tokio::test]
    async fn a_401_response_maps_to_credential_dead_not_token_expired() {
        let base = serve_once("HTTP/1.1 401 Unauthorized", "");
        let provider = test_provider(base);

        let error = provider.fetch(&usable_account()).await.unwrap_err();
        assert!(matches!(error, FetchError::CredentialDead));
    }

    #[tokio::test]
    async fn a_403_entitlement_error_maps_to_entitlement_missing() {
        let base = serve_once(
            "HTTP/1.1 403 Forbidden",
            r#"{"error":{"type":"EntitlementError"}}"#,
        );
        let provider = test_provider(base);

        let error = provider.fetch(&usable_account()).await.unwrap_err();
        assert!(matches!(error, FetchError::EntitlementMissing));
    }

    #[tokio::test]
    async fn a_plain_403_is_a_generic_failure_not_entitlement_missing() {
        let base = serve_once("HTTP/1.1 403 Forbidden", r#"{"error":{"type":"Other"}}"#);
        let provider = test_provider(base);

        let error = provider.fetch(&usable_account()).await.unwrap_err();
        assert!(matches!(error, FetchError::Failed(_)));
    }

    #[tokio::test]
    async fn a_429_response_maps_to_rate_limited() {
        let base = serve_once("HTTP/1.1 429 Too Many Requests", "");
        let provider = test_provider(base);

        let error = provider.fetch(&usable_account()).await.unwrap_err();
        assert!(matches!(error, FetchError::RateLimited));
    }

    #[tokio::test]
    async fn a_successful_response_is_returned_as_raw_bytes_for_parse_to_handle() {
        let body = r#"{"usage":{"rolling":{"percent":1.0}}}"#;
        let base = serve_once("HTTP/1.1 200 OK", body);
        let provider = test_provider(base);

        let response = provider.fetch(&usable_account()).await.unwrap();
        assert_eq!(response.status, 200);
        assert_eq!(response.body, body);
    }

    #[tokio::test]
    async fn an_unusable_account_never_reaches_the_network() {
        let provider = test_provider("http://127.0.0.1:1".to_string());
        let account = DiscoveredAccount {
            account_key: "opencode-go".to_string(),
            label: None,
            credential: CredentialState::Unusable(UnusableReason::EmptyValue),
        };

        let error = provider.fetch(&account).await.unwrap_err();
        assert!(matches!(error, FetchError::CredentialDead));
    }

    #[test]
    fn discover_returns_only_opencode_go_kind_accounts() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("auth.json"),
            r#"{"opencode-go":{"type":"api","key":"go-key"}}"#,
        )
        .unwrap();
        let provider = OpenCodeGoProvider::with_data_dir_for_test(dir.path().to_path_buf());

        let accounts = provider.discover().unwrap();
        assert_eq!(accounts.len(), 1);
        assert_eq!(accounts[0].account_key, "opencode-go");
    }

    #[test]
    fn discover_is_empty_when_nothing_is_configured() {
        let dir = tempfile::tempdir().unwrap();
        let provider = OpenCodeGoProvider::with_data_dir_for_test(dir.path().to_path_buf());
        assert!(provider.discover().unwrap().is_empty());
    }
}
