//! `CodexProvider` — quota polling for ChatGPT's `wham/usage` endpoint, one
//! instance per OpenAI account opencode has stored a credential for. Task:
//! `tasks/2026-09-06-dashboard-native-quota/contracts/T04-codex-provider.md`;
//! design: `tasks/2026-09-06-dashboard-native-quota.design.md` §6's
//! `CodexProvider` section. Ported from
//! `~/ws/OpenQuota/src-tauri/src/providers/codex/{client.rs,mapper.rs}`;
//! credential discovery is entirely T03's shared
//! `providers::opencode::credentials` module (read-only import) — this
//! module owns only the fetch/parse contract and the `KIND_OPENAI` filter.
//!
//! **The T04 contract's own correction supersedes design §7's original
//! JWT assumption.** The opencode `credential` table's `value` column
//! carries `expires` as a ms-epoch integer directly (`metadata.accountID`
//! is the `ChatGPT-Account-Id` header value) — no JWT decode needed, same
//! shape as Claude's `expiresAt`. T03's `credentials::CredentialValue`
//! already parses `expires` into `Credential::expires_at()`; this
//! provider has nothing further to do for the proactive-expiry case
//! beyond what `discover()` already returns — the scheduler (T05) is what
//! actually compares it against `EXPIRY_MARGIN`.

mod mapper;

use std::path::PathBuf;
use std::time::Duration;

use async_trait::async_trait;
use chrono::{DateTime, Utc};

use crate::quota::provider::{
    CredentialState, DiscoverError, DiscoveredAccount, FailureCause, FetchError, ParseError,
    Provider, QuotaSnapshot, RawResponse,
};
use crate::quota::providers::opencode::credentials;

const PROVIDER_ID: &str = "codex";
const USAGE_URL: &str = "https://chatgpt.com/backend-api/wham/usage";

pub struct CodexProvider {
    data_dir: PathBuf,
    http: reqwest::Client,
}

impl CodexProvider {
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
    /// tests (same reasoning as `OpenCodeGoProvider::with_data_dir_for_test`).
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

impl Default for CodexProvider {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl Provider for CodexProvider {
    fn provider_id(&self) -> &'static str {
        PROVIDER_ID
    }

    /// One `DiscoveredAccount` per `integration_id = 'openai'` row in
    /// opencode's `credential` table — `account_key` is
    /// `metadata.accountID` (T03's `credentials::classify_openai_row`),
    /// which doubles as the `ChatGPT-Account-Id` header value `fetch()`
    /// sends below.
    fn discover(&self) -> Result<Vec<DiscoveredAccount>, DiscoverError> {
        Ok(credentials::discover(&self.data_dir)?
            .into_iter()
            .filter(|row| row.kind == credentials::KIND_OPENAI)
            .map(|row| row.account)
            .collect())
    }

    async fn fetch(&self, account: &DiscoveredAccount) -> Result<RawResponse, FetchError> {
        fetch_from(&self.http, USAGE_URL, account).await
    }

    fn parse(
        &self,
        response: &RawResponse,
        now: DateTime<Utc>,
    ) -> Result<QuotaSnapshot, ParseError> {
        mapper::parse(response, now)
    }
}

/// Test-only wrapper that points `fetch()` at a fake local server instead
/// of the real `USAGE_URL` — mirrors `OpenCodeGoProvider`'s own
/// `TestProvider`.
#[cfg(test)]
struct TestProvider {
    inner: CodexProvider,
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
/// test-only `TestProvider` above. No status-code exceptions of Codex's
/// own — design §6 states the two exceptions (`EntitlementMissing`,
/// `CredentialDead`) both live in OpenCode Go's contract, not Codex's;
/// 401/403 here means what `Provider::fetch`'s own doc says it means by
/// default: `FetchError::TokenExpired`.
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
        // `ClaudeProvider::fetch`/`OpenCodeGoProvider::fetch_from` use for
        // the identical case).
        return Err(FetchError::Failed(FailureCause::Transport(
            "account has no usable credential".to_string(),
        )));
    };

    let response = http
        .get(usage_url)
        .bearer_auth(credential.token().expose_secret())
        .header("Accept", "application/json")
        .header("ChatGPT-Account-Id", account.account_key.as_str())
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

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::TcpListener;

    use rusqlite::{params, Connection};

    use super::*;
    use crate::quota::provider::{BearerToken, Credential, UnusableReason};

    fn usable_account(account_key: &str) -> DiscoveredAccount {
        DiscoveredAccount {
            account_key: account_key.to_string(),
            label: None,
            credential: CredentialState::Usable(Credential::new(
                BearerToken::new("access-token".to_string()),
                None,
            )),
        }
    }

    /// Same one-shot raw TCP responder `OpenCodeGoProvider`'s/
    /// `ClaudeProvider`'s own tests use — writes the response regardless
    /// of whether anyone reads the request it captured.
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

    /// Variant that also hands back the raw request bytes, for the one
    /// test that needs to inspect a header — `serve_once` above discards
    /// the request rather than blocking on a channel no one drains.
    fn serve_once_capturing(
        status_line: &str,
        body: &str,
    ) -> (String, std::sync::mpsc::Receiver<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let status_line = status_line.to_string();
        let body = body.to_string();
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buffer = [0_u8; 4096];
            let count = stream.read(&mut buffer).unwrap();
            write!(
                stream,
                "{status_line}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
            .unwrap();
            let _ = sender.send(String::from_utf8_lossy(&buffer[..count]).into_owned());
        });
        (format!("http://{addr}"), receiver)
    }

    fn test_provider(usage_url: String) -> TestProvider {
        CodexProvider::with_data_dir_for_test(std::env::temp_dir())
            .with_usage_url_for_test(usage_url)
    }

    // --- fetch() ---

    #[tokio::test]
    async fn fetch_sends_the_account_id_header() {
        let (base, request) = serve_once_capturing("HTTP/1.1 200 OK", r#"{}"#);
        let provider = test_provider(base);

        provider
            .fetch(&usable_account("account-123"))
            .await
            .unwrap();

        let request = request
            .recv_timeout(std::time::Duration::from_secs(1))
            .unwrap();
        assert!(
            request
                .to_ascii_lowercase()
                .contains("chatgpt-account-id: account-123"),
            "request did not carry the account id header: {request}"
        );
    }

    #[tokio::test]
    async fn a_401_response_maps_to_token_expired() {
        let base = serve_once("HTTP/1.1 401 Unauthorized", "");
        let provider = test_provider(base);

        let error = provider
            .fetch(&usable_account("account-1"))
            .await
            .unwrap_err();
        assert!(matches!(error, FetchError::TokenExpired));
    }

    #[tokio::test]
    async fn a_403_response_also_maps_to_token_expired() {
        let base = serve_once("HTTP/1.1 403 Forbidden", "");
        let provider = test_provider(base);

        let error = provider
            .fetch(&usable_account("account-1"))
            .await
            .unwrap_err();
        assert!(matches!(error, FetchError::TokenExpired));
    }

    #[tokio::test]
    async fn a_429_response_maps_to_rate_limited() {
        let base = serve_once("HTTP/1.1 429 Too Many Requests", "");
        let provider = test_provider(base);

        let error = provider
            .fetch(&usable_account("account-1"))
            .await
            .unwrap_err();
        assert!(matches!(error, FetchError::RateLimited));
    }

    #[tokio::test]
    async fn a_successful_response_is_returned_as_raw_bytes_for_parse_to_handle() {
        let body = r#"{"rate_limit":{"primary_window":{"used_percent":1}}}"#;
        let base = serve_once("HTTP/1.1 200 OK", body);
        let provider = test_provider(base);

        let response = provider.fetch(&usable_account("account-1")).await.unwrap();
        assert_eq!(response.status, 200);
        assert_eq!(response.body, body);
    }

    #[tokio::test]
    async fn an_unusable_account_never_reaches_the_network() {
        let provider = test_provider("http://127.0.0.1:1".to_string());
        let account = DiscoveredAccount {
            account_key: "account-1".to_string(),
            label: None,
            credential: CredentialState::Unusable(UnusableReason::EmptyValue),
        };

        let error = provider.fetch(&account).await.unwrap_err();
        assert!(matches!(error, FetchError::Failed(_)));
    }

    // --- discover() ---

    fn create_fixture_db(path: &std::path::Path) -> Connection {
        let connection = Connection::open(path).unwrap();
        connection
            .execute_batch(
                "CREATE TABLE credential (
                    id TEXT PRIMARY KEY,
                    integration_id TEXT,
                    label TEXT,
                    value TEXT,
                    active INTEGER,
                    time_created INTEGER
                );",
            )
            .unwrap();
        connection
    }

    fn insert_openai_row(
        connection: &Connection,
        id: &str,
        account_id: &str,
        access: &str,
        expires_ms: i64,
    ) {
        let value = serde_json::json!({
            "type": "oauth",
            "methodID": "oauth",
            "refresh": "refresh-secret-should-never-be-read",
            "access": access,
            "expires": expires_ms,
            "metadata": { "accountID": account_id },
        });
        connection
            .execute(
                "INSERT INTO credential (id, integration_id, label, value) VALUES (?1, 'openai', 'default', ?2)",
                params![id, value.to_string()],
            )
            .unwrap();
    }

    #[test]
    fn discover_returns_only_openai_kind_accounts_keyed_by_account_id() {
        let dir = tempfile::tempdir().unwrap();
        let connection = create_fixture_db(&dir.path().join("opencode.db"));
        insert_openai_row(
            &connection,
            "cred-1",
            "littleluck",
            "sk-access",
            4_102_444_800_000,
        );
        drop(connection);

        let provider = CodexProvider::with_data_dir_for_test(dir.path().to_path_buf());
        let accounts = provider.discover().unwrap();

        assert_eq!(accounts.len(), 1);
        assert_eq!(accounts[0].account_key, "littleluck");
        let CredentialState::Usable(credential) = &accounts[0].credential else {
            panic!("expected usable, got {:?}", accounts[0].credential);
        };
        assert_eq!(credential.token().expose_secret(), "sk-access");
    }

    #[test]
    fn discover_is_empty_when_nothing_is_configured() {
        let dir = tempfile::tempdir().unwrap();
        let provider = CodexProvider::with_data_dir_for_test(dir.path().to_path_buf());
        assert!(provider.discover().unwrap().is_empty());
    }

    /// Required fixture #4 (T04 contract): an account whose `expires` is
    /// inside `EXPIRY_MARGIN`. This provider doesn't own the margin
    /// comparison itself (the scheduler does, every tick) — what this
    /// test proves is that `CodexProvider::discover()`, filtering T03's
    /// shared credential source down to `KIND_OPENAI`, still carries the
    /// ms-epoch `expires` value through accurately (no JWT decode, per
    /// this task's own contract correction) so the scheduler has
    /// something correct to compare.
    #[test]
    fn discover_carries_an_expiry_inside_the_margin_through_accurately() {
        let dir = tempfile::tempdir().unwrap();
        let connection = create_fixture_db(&dir.path().join("opencode.db"));
        let now = Utc::now();
        let expires_at_ms = (now + chrono::Duration::minutes(1)).timestamp_millis();
        insert_openai_row(
            &connection,
            "cred-1",
            "littleluck",
            "sk-access",
            expires_at_ms,
        );
        drop(connection);

        let provider = CodexProvider::with_data_dir_for_test(dir.path().to_path_buf());
        let accounts = provider.discover().unwrap();

        let CredentialState::Usable(credential) = &accounts[0].credential else {
            panic!("expected usable, got {:?}", accounts[0].credential);
        };
        let expires_at = credential
            .expires_at()
            .expect("expires was present in the fixture");
        assert_eq!(expires_at.timestamp_millis(), expires_at_ms);
        assert!(
            expires_at - now <= chrono::Duration::minutes(5),
            "expiry should be inside the 5-minute margin the scheduler checks against"
        );
    }

    /// Contrast case, mirroring Claude's own credentials tests: an expiry
    /// an hour out is also carried through accurately and correctly lands
    /// outside the margin — proving the test above isn't passing by
    /// coincidence.
    #[test]
    fn discover_carries_an_expiry_outside_the_margin_through_accurately() {
        let dir = tempfile::tempdir().unwrap();
        let connection = create_fixture_db(&dir.path().join("opencode.db"));
        let now = Utc::now();
        let expires_at_ms = (now + chrono::Duration::hours(1)).timestamp_millis();
        insert_openai_row(
            &connection,
            "cred-1",
            "littleluck",
            "sk-access",
            expires_at_ms,
        );
        drop(connection);

        let provider = CodexProvider::with_data_dir_for_test(dir.path().to_path_buf());
        let accounts = provider.discover().unwrap();

        let CredentialState::Usable(credential) = &accounts[0].credential else {
            panic!("expected usable, got {:?}", accounts[0].credential);
        };
        let expires_at = credential
            .expires_at()
            .expect("expires was present in the fixture");
        assert_eq!(expires_at.timestamp_millis(), expires_at_ms);
        assert!(expires_at - now > chrono::Duration::minutes(5));
    }

    /// Two accounts (`littleluck`/`biztier`, the two real accounts named
    /// in this task's contract) are both returned independently — proves
    /// the "one instance spawned per discovered account" guarantee at the
    /// `discover()` level (spawning the instances themselves is the
    /// scheduler's job, not this provider's).
    #[test]
    fn discover_returns_one_entry_per_openai_account() {
        let dir = tempfile::tempdir().unwrap();
        let connection = create_fixture_db(&dir.path().join("opencode.db"));
        insert_openai_row(&connection, "cred-1", "littleluck", "sk-access-1", 0);
        insert_openai_row(&connection, "cred-2", "biztier", "sk-access-2", 0);
        drop(connection);

        let provider = CodexProvider::with_data_dir_for_test(dir.path().to_path_buf());
        let accounts = provider.discover().unwrap();

        assert_eq!(accounts.len(), 2);
        let keys: Vec<&str> = accounts.iter().map(|a| a.account_key.as_str()).collect();
        assert!(keys.contains(&"littleluck"));
        assert!(keys.contains(&"biztier"));
    }
}
