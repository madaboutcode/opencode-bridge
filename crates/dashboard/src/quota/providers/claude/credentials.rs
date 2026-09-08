//! Claude Code's own credential sources — the file at
//! `$CLAUDE_CONFIG_DIR/.credentials.json` (default `~/.claude`) and the
//! macOS Keychain service `Claude Code-credentials`. Ported from
//! `~/ws/OpenQuota/src-tauri/src/providers/claude/auth.rs:333-411`
//! (`load_candidates`/`load_candidates_with_environment`) and `:497-501`
//! (`claude_home`) — trimmed to what this port actually needs: no CLI
//! refresh (R5 forbids any refresh call this crate makes), no
//! multi-account discovery (`auth.rs`'s `ClaudeCredentialScope`/
//! `accounts.rs` machinery — not part of this task's scope per the T02
//! contract, which cites only `auth.rs:333-411`), no
//! `CLAUDE_CODE_OAUTH_TOKEN` environment override (same reason).

use std::path::{Path, PathBuf};

use chrono::DateTime;
use serde::Deserialize;

use crate::quota::provider::{
    BearerToken, Credential, CredentialState, DiscoverError, DiscoveredAccount,
    StoreUnreadableReason, UnusableReason,
};

/// Claude Code is a single-account provider from this crate's point of
/// view — one fixed key, like OpenCode Go's (design §6's
/// `OpenCodeGoProvider` section).
const ACCOUNT_KEY: &str = "default";

/// `auth.rs`'s `format!("Claude Code{suffix}-credentials")` with the
/// (never-taken-in-this-port) staging/local-oauth `suffix` dropped —
/// `auth.rs`'s `resolved_oauth_settings` (lines 420-438) is outside the
/// T02 contract's cited port range (`:333-411` only).
#[allow(dead_code)]
const KEYCHAIN_SERVICE: &str = "Claude Code-credentials";

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct ClaudeOAuth {
    access_token: Option<String>,
    /// Milliseconds since the epoch, straight off the wire — no JWT decode
    /// needed (design §6's `ClaudeProvider` GUARANTEES section).
    expires_at: Option<f64>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct ClaudeCredentialsFile {
    claude_ai_oauth: Option<ClaudeOAuth>,
}

/// `$CLAUDE_CONFIG_DIR` if set, else `~/.claude` — `auth.rs`'s
/// `claude_home` verbatim.
pub(super) fn claude_config_dir() -> PathBuf {
    std::env::var_os("CLAUDE_CONFIG_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            std::env::var_os("HOME")
                .map(PathBuf::from)
                .unwrap_or_default()
                .join(".claude")
        })
}

/// Reads both credential sources for `config_dir` and returns the single
/// Claude Code account they describe, or an empty list if neither source
/// has a credential-shaped row at all (never logged in — matches
/// `auth.rs`'s own "no candidates" outcome, not an error; mirrors the
/// opencode db-missing precedent in design §6: "missing entirely → empty
/// account list, no warning"). `check_keychain` exists purely for
/// testability (see `ClaudeProvider::with_config_dir_for_test`, `super`):
/// production always passes `true`. The real macOS Keychain item this
/// dashboard would otherwise read on every test run belongs to whatever
/// Claude Code account is actually logged in on the machine running the
/// tests, which would make discovery tests both machine-dependent and
/// liable to trigger a Keychain access prompt in a sandboxed test run.
pub(super) fn discover(
    config_dir: &Path,
    check_keychain: bool,
) -> Result<Vec<DiscoveredAccount>, DiscoverError> {
    if check_keychain {
        if let Some(bytes) = read_keychain_bytes()? {
            return Ok(vec![account_from_bytes(&bytes)]);
        }
    }
    match read_file_bytes(config_dir)? {
        Some(bytes) => Ok(vec![account_from_bytes(&bytes)]),
        None => Ok(Vec::new()),
    }
}

fn credential_file_path(config_dir: &Path) -> PathBuf {
    config_dir.join(".credentials.json")
}

/// `Ok(None)` for "no such file" (not logged in — not an error); `Err` for
/// anything else (permission denied, not a regular file, ...), carrying
/// only `std::io::Error`'s own `Display` via the sanctioned
/// `StoreUnreadableReason::from` conversion (provider.rs's own doc: "kind
/// + OS code, never a path's content").
fn read_file_bytes(config_dir: &Path) -> Result<Option<Vec<u8>>, DiscoverError> {
    match std::fs::read(credential_file_path(config_dir)) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(DiscoverError::StoreUnreadable(StoreUnreadableReason::from(
            error,
        ))),
    }
}

#[cfg(target_os = "macos")]
fn read_keychain_bytes() -> Result<Option<Vec<u8>>, DiscoverError> {
    use security_framework::passwords::{generic_password, PasswordOptions};

    // Same "item not found" OSStatus OpenQuota's own credential store
    // reader checks for (`credential_store.rs`'s `MACOS_ITEM_NOT_FOUND`).
    const ITEM_NOT_FOUND: i32 = -25_300;

    // `auth.rs`'s `keychain_accounts`: the current user, then a bare
    // empty-string account (older Claude Code versions wrote under one or
    // the other).
    let mut accounts = vec![std::env::var("USER").unwrap_or_default(), String::new()];
    accounts.dedup();

    for account in accounts {
        match generic_password(PasswordOptions::new_generic_password(
            KEYCHAIN_SERVICE,
            &account,
        )) {
            Ok(bytes) => return Ok(Some(bytes)),
            Err(error) if error.code() == ITEM_NOT_FOUND => continue,
            Err(error) => {
                // `security_framework::base::Error`'s `Display` is an
                // OSStatus code/description, not a value read from a
                // keychain item — the same discipline
                // `StoreUnreadableReason::Keychain`'s own doc comment
                // requires.
                return Err(DiscoverError::StoreUnreadable(
                    StoreUnreadableReason::Keychain(error.to_string()),
                ));
            }
        }
    }
    Ok(None)
}

#[cfg(not(target_os = "macos"))]
fn read_keychain_bytes() -> Result<Option<Vec<u8>>, DiscoverError> {
    Ok(None)
}

fn account_from_bytes(bytes: &[u8]) -> DiscoveredAccount {
    DiscoveredAccount {
        account_key: ACCOUNT_KEY.to_string(),
        label: None,
        credential: parse_credential_state(bytes),
    }
}

/// Never a `DiscoverError` for a parse failure inside the row itself — a
/// credential-shaped row that exists but can't yield a usable secret is a
/// visible `CredentialState::Unusable`, not a dropped row or a store-level
/// error (`Provider::discover`'s own doc comment). Never calls
/// `.to_string()`/`Display` on the `serde_json::Error` from a failed parse
/// (R7): the `Err(_)` arm below discards it entirely and reports only the
/// closed `UnusableReason::UnparseableJson` variant.
fn parse_credential_state(bytes: &[u8]) -> CredentialState {
    let document: ClaudeCredentialsFile = match serde_json::from_slice(bytes) {
        Ok(document) => document,
        Err(_) => return CredentialState::Unusable(UnusableReason::UnparseableJson),
    };
    let Some(oauth) = document.claude_ai_oauth else {
        return CredentialState::Unusable(UnusableReason::MissingField);
    };
    let Some(access_token) = oauth
        .access_token
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    else {
        return CredentialState::Unusable(UnusableReason::EmptyValue);
    };
    let expires_at = oauth
        .expires_at
        .and_then(|millis| DateTime::from_timestamp_millis(millis as i64));
    CredentialState::Usable(Credential::new(
        BearerToken::new(access_token.to_string()),
        expires_at,
    ))
}

#[cfg(test)]
mod tests {
    use chrono::Utc;

    use super::*;

    fn write_credentials(dir: &Path, body: &str) {
        std::fs::write(credential_file_path(dir), body).unwrap();
    }

    #[test]
    fn no_file_and_no_keychain_check_yields_no_accounts() {
        let dir = tempfile::tempdir().unwrap();
        let accounts = discover(dir.path(), false).unwrap();
        assert!(accounts.is_empty());
    }

    #[test]
    fn a_full_credential_file_yields_a_usable_account() {
        let dir = tempfile::tempdir().unwrap();
        write_credentials(
            dir.path(),
            r#"{"claudeAiOauth":{"accessToken":"sk-ant-real-token","expiresAt":4102444800000}}"#,
        );

        let accounts = discover(dir.path(), false).unwrap();

        assert_eq!(accounts.len(), 1);
        assert_eq!(accounts[0].account_key, "default");
        assert_eq!(accounts[0].label, None);
        let CredentialState::Usable(credential) = &accounts[0].credential else {
            panic!(
                "expected a usable credential, got {:?}",
                accounts[0].credential
            );
        };
        assert_eq!(credential.token().expose_secret(), "sk-ant-real-token");
    }

    #[test]
    fn an_empty_access_token_is_unusable() {
        let dir = tempfile::tempdir().unwrap();
        write_credentials(dir.path(), r#"{"claudeAiOauth":{"accessToken":"   "}}"#);

        let accounts = discover(dir.path(), false).unwrap();

        assert_eq!(accounts.len(), 1);
        assert!(matches!(
            accounts[0].credential,
            CredentialState::Unusable(UnusableReason::EmptyValue)
        ));
    }

    #[test]
    fn a_document_with_no_oauth_field_is_unusable() {
        let dir = tempfile::tempdir().unwrap();
        write_credentials(dir.path(), "{}");

        let accounts = discover(dir.path(), false).unwrap();

        assert_eq!(accounts.len(), 1);
        assert!(matches!(
            accounts[0].credential,
            CredentialState::Unusable(UnusableReason::MissingField)
        ));
    }

    #[test]
    fn unparseable_json_is_unusable_not_a_discover_error() {
        let dir = tempfile::tempdir().unwrap();
        write_credentials(dir.path(), "not json");

        let accounts = discover(dir.path(), false).unwrap();

        assert_eq!(accounts.len(), 1);
        assert!(matches!(
            accounts[0].credential,
            CredentialState::Unusable(UnusableReason::UnparseableJson)
        ));
    }

    /// The T02 contract's third required fixture case: a credential whose
    /// `expiresAt` sits inside the margin the scheduler (T05) will later
    /// check it against. This provider doesn't own `EXPIRY_MARGIN` or the
    /// comparison itself (that's the scheduler's job, re-read from
    /// `discover()` every tick per design §6) — what it owns is getting
    /// the millisecond-epoch → `DateTime<Utc>` conversion right, which is
    /// what this test actually proves: the parsed `expires_at` lands
    /// exactly on the millisecond this fixture declared, and that value is
    /// in fact within a 5-minute margin of "now" (the same value design §6
    /// names for `EXPIRY_MARGIN`), not just coincidentally close.
    #[test]
    fn credential_inside_the_expiry_margin_parses_to_an_accurate_close_expiry() {
        let dir = tempfile::tempdir().unwrap();
        let now = Utc::now();
        let expires_at_ms = (now + chrono::Duration::minutes(1)).timestamp_millis();
        write_credentials(
            dir.path(),
            &format!(
                r#"{{"claudeAiOauth":{{"accessToken":"token","expiresAt":{expires_at_ms}}}}}"#
            ),
        );

        let accounts = discover(dir.path(), false).unwrap();

        let CredentialState::Usable(credential) = &accounts[0].credential else {
            panic!(
                "expected a usable credential, got {:?}",
                accounts[0].credential
            );
        };
        let expires_at = credential
            .expires_at()
            .expect("expiresAt was present in the fixture");
        assert_eq!(expires_at.timestamp_millis(), expires_at_ms);
        assert!(
            expires_at - now <= chrono::Duration::minutes(5),
            "expiry should be inside the 5-minute margin the scheduler checks against"
        );
    }

    /// Contrast case: an expiry an hour out parses accurately too, and is
    /// correctly outside the margin — proving the test above isn't passing
    /// by coincidence (e.g. a conversion that always reports "now").
    #[test]
    fn credential_outside_the_expiry_margin_parses_to_an_accurate_distant_expiry() {
        let dir = tempfile::tempdir().unwrap();
        let now = Utc::now();
        let expires_at_ms = (now + chrono::Duration::hours(1)).timestamp_millis();
        write_credentials(
            dir.path(),
            &format!(
                r#"{{"claudeAiOauth":{{"accessToken":"token","expiresAt":{expires_at_ms}}}}}"#
            ),
        );

        let accounts = discover(dir.path(), false).unwrap();

        let CredentialState::Usable(credential) = &accounts[0].credential else {
            panic!(
                "expected a usable credential, got {:?}",
                accounts[0].credential
            );
        };
        let expires_at = credential
            .expires_at()
            .expect("expiresAt was present in the fixture");
        assert_eq!(expires_at.timestamp_millis(), expires_at_ms);
        assert!(expires_at - now > chrono::Duration::minutes(5));
    }

    /// A credential file present but with no `expiresAt` at all (schema
    /// Claude Code could plausibly ship, e.g. a static key) is still
    /// usable — `expires_at()` is `None`, not a parse failure.
    #[test]
    fn a_credential_with_no_expiry_field_is_still_usable() {
        let dir = tempfile::tempdir().unwrap();
        write_credentials(dir.path(), r#"{"claudeAiOauth":{"accessToken":"token"}}"#);

        let accounts = discover(dir.path(), false).unwrap();

        let CredentialState::Usable(credential) = &accounts[0].credential else {
            panic!(
                "expected a usable credential, got {:?}",
                accounts[0].credential
            );
        };
        assert_eq!(credential.expires_at(), None);
    }
}
