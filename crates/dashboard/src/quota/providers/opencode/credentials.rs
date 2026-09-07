//! opencode's own credential sources — the `credential` table inside
//! `opencode.db` and the `opencode-go.key` field inside `auth.json`.
//! Shared by this task's own `OpenCodeGoProvider` (`super::mod`, filters
//! for [`KIND_OPENCODE_GO`]) and T04's `CodexProvider`
//! (`providers::codex`, filters for [`KIND_OPENAI`]) — a schema/merge
//! change here never needs a matching change in either concrete provider.
//! Ported from `~/ws/OpenQuota/src-tauri/src/providers/opencode/
//! {paths.rs,credentials.rs}`, trimmed to what this port needs: no
//! multi-db-file (`opencode-next.db` channel) scanning (T03 contract
//! names one file, `opencode.db`), no JWT decode of `access` (superseded —
//! see the R7 correction below), no `reload_account` (nothing here
//! re-reads a single credential by id; the scheduler re-runs `discover()`
//! whole, same as every other provider).
//!
//! **R7/R5 (decisions.md, pre-task addition): the credential table's
//! `value` column is `{type, methodID, refresh, access, expires,
//! metadata: {accountID}}` — `refresh` is a second, longer-lived secret
//! nothing in this feature needs.** [`CredentialValue`] below declares
//! only `access`, `expires`, and `metadata.accountID` — no `refresh`
//! field, so serde drops it on deserialize and it never exists in this
//! process's memory at all (a stronger form of R5's "structurally absent"
//! than merely not calling a refresh endpoint).
//!
//! **R7 (contract's own highest-stakes note): a serde_json data-type
//! error's `Display` embeds the offending input verbatim (proven in
//! `provider.rs`'s own `parse_error_does_not_leak_offending_value`
//! test).** Every `serde_json::from_str`/`from_slice` call below that can
//! see this blob discards the `Err` immediately (`Err(_) => ...`) — never
//! stores, logs, or converts it via `.to_string()`/`Display`. A row whose
//! JSON doesn't parse becomes `UnusableReason::UnparseableJson`, a closed
//! reason with no payload, not a wrapped error.

use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};

use rusqlite::{types::ValueRef, Connection, OpenFlags, Row};
use serde::Deserialize;
use serde_json::Value;

use crate::quota::provider::{
    BearerToken, Credential, CredentialState, DiscoverError, DiscoveredAccount,
    SchemaMismatchReason, StoreUnreadableReason, UnusableReason,
};

/// Kind for every account the `credential` table's `integration_id =
/// 'openai'` rows yield — T04's `CodexProvider` filters
/// [`discover`]'s output for this.
pub(crate) const KIND_OPENAI: &str = "openai";
/// Kind for the single account `auth.json`'s `opencode-go.key` yields —
/// this task's own `OpenCodeGoProvider` filters for this.
pub(crate) const KIND_OPENCODE_GO: &str = "opencode-go";

/// OpenCode Go has exactly one account, keyed by this fixed constant —
/// same pattern as Claude's `ACCOUNT_KEY` (`providers/claude/
/// credentials.rs`): a single-account provider's identity is a compile-
/// time literal, not anything read off the wire.
const OPENCODE_GO_ACCOUNT_KEY: &str = "opencode-go";

/// `auth.json` is a small, hand-edited-adjacent config file; a
/// multi-megabyte one is already anomalous. Ported from `opencode/
/// paths.rs`'s own `MAX_AUTH_FILE_BYTES` — refusing to parse an
/// oversized file is a cheap defensive bound, not a claim about what a
/// legitimate file looks like.
const MAX_AUTH_FILE_BYTES: u64 = 1024 * 1024;

const REQUIRED_CREDENTIAL_COLUMNS: [&str; 4] = ["id", "integration_id", "label", "value"];

/// One opencode-sourced account before a concrete provider filters it by
/// [`kind`](Self::kind). Exists so [`discover`] can return accounts of
/// more than one kind from a single call without either concrete
/// provider needing to know how the other one's accounts are shaped.
pub(crate) struct OpenCodeCredentialRow {
    /// [`KIND_OPENAI`] or [`KIND_OPENCODE_GO`] today — a third kind is
    /// exactly what the merge in [`discover`] is written to accept without
    /// a code change (see its own doc comment).
    pub kind: &'static str,
    pub account: DiscoveredAccount,
}

/// The `credential` table's `value` column, deserialized. Declares only
/// the fields this port actually uses — see this module's own top-level
/// doc comment for why `refresh` has no field here at all.
#[derive(Deserialize)]
struct CredentialValue {
    access: Option<String>,
    /// Milliseconds since the epoch, straight off the wire — same shape
    /// as Claude's `expiresAt` (`providers/claude/credentials.rs`), no
    /// JWT decode needed (design §6's original assumption, superseded by
    /// the R7 correction in this task's contract).
    #[allow(dead_code)]
    expires: Option<i64>,
    metadata: Option<CredentialMetadata>,
}

#[derive(Deserialize)]
struct CredentialMetadata {
    #[serde(rename = "accountID")]
    account_id: Option<String>,
}

/// `OPENCODE_DATA_DIR` env → `XDG_DATA_HOME`/opencode → else
/// `~/.local/share/opencode` — opencode's own resolution order
/// (`opencode/paths.rs`'s `data_directory`).
pub(crate) fn data_directory() -> PathBuf {
    resolve_data_directory(|name| std::env::var(name).ok())
}

fn resolve_data_directory(environment: impl Fn(&str) -> Option<String>) -> PathBuf {
    let home = home_directory();
    if let Some(configured) = environment("OPENCODE_DATA_DIR").and_then(non_empty) {
        return expand_home(&configured, &home);
    }
    if let Some(xdg) = environment("XDG_DATA_HOME").and_then(non_empty) {
        return expand_home(&xdg, &home).join("opencode");
    }
    home.join(".local").join("share").join("opencode")
}

fn home_directory() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default()
}

fn expand_home(value: &str, home: &Path) -> PathBuf {
    if value == "~" {
        return home.to_path_buf();
    }
    if let Some(rest) = value.strip_prefix("~/") {
        return home.join(rest);
    }
    PathBuf::from(value)
}

fn non_empty(value: String) -> Option<String> {
    let trimmed = value.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

/// Reads both credential sources under `data_dir` and returns every
/// account either one describes, generic over [kind](OpenCodeCredentialRow::kind)
/// — see [`merge_prefer_db`]'s own doc comment for the precedence rule.
/// Both reads are read-only (`SQLITE_OPEN_READ_ONLY` / plain `fs::read`).
pub(crate) fn discover(data_dir: &Path) -> Result<Vec<OpenCodeCredentialRow>, DiscoverError> {
    let db_accounts = read_db_openai_accounts(&data_dir.join("opencode.db"))?;
    let file_account = read_auth_json_go_account(data_dir)?;

    let mut by_kind: HashMap<&'static str, Vec<DiscoveredAccount>> = HashMap::new();
    if !db_accounts.is_empty() {
        by_kind.insert(KIND_OPENAI, db_accounts);
    }
    merge_prefer_db(
        &mut by_kind,
        file_account
            .into_iter()
            .map(|account| (KIND_OPENCODE_GO, vec![account])),
    );

    let mut rows = Vec::new();
    for (kind, mut accounts) in by_kind {
        apply_label_fallback(&mut accounts);
        rows.extend(
            accounts
                .into_iter()
                .map(|account| OpenCodeCredentialRow { kind, account }),
        );
    }
    Ok(rows)
}

/// **Generic merge, not a `kind == "opencode-go"` conditional** (T03
/// contract's own wording). A kind already present in `db` (today: only
/// [`KIND_OPENAI`], since the db read below only ever queries
/// `integration_id = 'openai'`) is left untouched; a kind absent from
/// `db` is filled in from `file` (today: only [`KIND_OPENCODE_GO`]).
/// Today the two sources never actually produce the same kind, so this
/// never has a real collision to resolve — but the mechanism itself
/// (`entry().or_insert(..)`) doesn't know that; if opencode ever starts
/// writing an `opencode-go`-kind row into the db, this precedence picks
/// it up with no change here (proven directly, not by inspection, in
/// `merge_prefers_the_first_sources_kind_over_the_seconds` below).
fn merge_prefer_db(
    db: &mut HashMap<&'static str, Vec<DiscoveredAccount>>,
    file: impl IntoIterator<Item = (&'static str, Vec<DiscoveredAccount>)>,
) {
    for (kind, accounts) in file {
        db.entry(kind).or_insert(accounts);
    }
}

/// design §6: "when `label` is `None` and the account isn't alone, the
/// display falls back to the account's own `account_key`." Applied once
/// per kind group here (not by either concrete provider) since a kind
/// group is exactly the set of accounts sharing one identity namespace —
/// applying it anywhere else would need the same grouping recomputed.
fn apply_label_fallback(accounts: &mut [DiscoveredAccount]) {
    if accounts.len() <= 1 {
        return;
    }
    for account in accounts.iter_mut() {
        if account.label.is_none() {
            account.label = Some(account.account_key.clone());
        }
    }
}

fn usable_label(raw: Option<&str>) -> Option<String> {
    let label = raw?.trim();
    if label.is_empty() || label.eq_ignore_ascii_case("default") {
        None
    } else {
        Some(label.to_owned())
    }
}

/// `opencode.db`'s `credential` table, `integration_id = 'openai'` rows
/// only. Missing file → `Ok(vec![])` (not installed, not an error —
/// matches `opencode/credentials.rs`'s own "not installed" branch);
/// present-but-unreadable/wrong-shape → a scoped `DiscoverError`; a
/// row whose own JSON blob is bad → `CredentialState::Unusable`, folded
/// into the returned `DiscoveredAccount` rather than dropped.
fn read_db_openai_accounts(db_path: &Path) -> Result<Vec<DiscoveredAccount>, DiscoverError> {
    if !db_path.is_file() {
        return Ok(Vec::new());
    }
    let connection = Connection::open_with_flags(db_path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(sqlite_unreadable)?;
    ensure_credential_schema(&connection)?;

    let mut statement = connection
        .prepare("SELECT id, label, value FROM credential WHERE integration_id = 'openai' ORDER BY id ASC")
        .map_err(sqlite_unreadable)?;
    let mut rows = statement.query([]).map_err(sqlite_unreadable)?;

    let mut accounts = Vec::new();
    while let Some(row) = rows.next().map_err(sqlite_unreadable)? {
        // A row missing its own `id` or `value` (a NULL primary key or
        // NULL blob) has nothing to build even a fallback identity from
        // — skipped, distinct from "value present but bad" below, which
        // always yields a row via the `id` fallback.
        let Some(row_id) = row_text(row, 0) else {
            continue;
        };
        let Some(raw_value) = row_text(row, 2) else {
            continue;
        };
        let label = row_text(row, 1);
        accounts.push(classify_openai_row(&row_id, label.as_deref(), &raw_value));
    }
    Ok(accounts)
}

/// **Verified empirically not to leak file content** — same discipline as
/// `provider.rs`'s own `store_unreadable_does_not_leak_content` test,
/// which this module's `sqlite_open_error_does_not_leak_content` below
/// re-proves against this specific call path (opening a plaintext file as
/// the credential db). Reserved for open/connection/query-preparation
/// failures only — a row's own `value` blob failing to parse is handled
/// separately by [`classify_openai_row`], never through this path.
fn sqlite_unreadable(error: rusqlite::Error) -> DiscoverError {
    DiscoverError::StoreUnreadable(StoreUnreadableReason::from(error))
}

fn ensure_credential_schema(connection: &Connection) -> Result<(), DiscoverError> {
    let exists: bool = connection
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'credential')",
            [],
            |row| row.get(0),
        )
        .map_err(sqlite_unreadable)?;
    if !exists {
        return Err(DiscoverError::SchemaMismatch(
            SchemaMismatchReason::MissingField("credential"),
        ));
    }

    let mut statement = connection
        .prepare("PRAGMA table_info(credential)")
        .map_err(sqlite_unreadable)?;
    let mut rows = statement.query([]).map_err(sqlite_unreadable)?;
    let mut columns = std::collections::HashSet::new();
    while let Some(row) = rows.next().map_err(sqlite_unreadable)? {
        if let Some(name) = row_text(row, 1) {
            columns.insert(name);
        }
    }
    for required in REQUIRED_CREDENTIAL_COLUMNS {
        if !columns.contains(required) {
            return Err(DiscoverError::SchemaMismatch(
                SchemaMismatchReason::MissingField(required),
            ));
        }
    }
    Ok(())
}

/// Classifies one `credential` row into a `DiscoveredAccount` — never
/// drops it (T03 contract: "a row with an unusable secret produces
/// `CredentialState::Unusable(reason)`, never a dropped row"). Identity
/// prefers `metadata.accountID` (what T04 needs for its
/// `ChatGPT-Account-Id` header); when that itself is what's missing/bad,
/// falls back to the row's own db `id` so the row still renders as
/// *something* rather than disappearing.
fn classify_openai_row(row_id: &str, label: Option<&str>, raw_value: &str) -> DiscoveredAccount {
    let label = usable_label(label);
    let parsed: CredentialValue = match serde_json::from_str(raw_value) {
        Ok(parsed) => parsed,
        Err(_) => {
            return DiscoveredAccount {
                account_key: row_id.to_owned(),
                label,
                credential: CredentialState::Unusable(UnusableReason::UnparseableJson),
            };
        }
    };

    let account_id = parsed
        .metadata
        .and_then(|metadata| metadata.account_id)
        .map(|id| id.trim().to_owned())
        .filter(|id| !id.is_empty());
    let Some(account_id) = account_id else {
        return DiscoveredAccount {
            account_key: row_id.to_owned(),
            label,
            credential: CredentialState::Unusable(UnusableReason::MissingField),
        };
    };

    match parsed.access.as_deref().map(str::trim) {
        None => DiscoveredAccount {
            account_key: account_id,
            label,
            credential: CredentialState::Unusable(UnusableReason::MissingField),
        },
        Some("") => DiscoveredAccount {
            account_key: account_id,
            label,
            credential: CredentialState::Unusable(UnusableReason::EmptyValue),
        },
        Some(access) => {
            let expires_at = parsed
                .expires
                .and_then(chrono::DateTime::<chrono::Utc>::from_timestamp_millis);
            DiscoveredAccount {
                account_key: account_id,
                label,
                credential: CredentialState::Usable(Credential::new(
                    BearerToken::new(access.to_owned()),
                    expires_at,
                )),
            }
        }
    }
}

/// `auth.json`'s `opencode-go.key` field. Missing file, or the file
/// present but the `opencode-go` entry simply absent → `Ok(None)` (no Go
/// account configured — not an error, mirrors the db-missing precedent
/// above). Present-but-unreadable at the filesystem level (permission
/// denied, not a regular file, oversized) → `DiscoverError`. Present,
/// readable, but the JSON itself is bad or the key is empty → `Ok(Some(_))`
/// with `CredentialState::Unusable` — same "never a dropped row"
/// treatment `classify_openai_row` gives a bad db row, applied to
/// `auth.json`'s one virtual row.
fn read_auth_json_go_account(data_dir: &Path) -> Result<Option<DiscoveredAccount>, DiscoverError> {
    let path = data_dir.join("auth.json");
    let file = match std::fs::File::open(&path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => {
            return Err(DiscoverError::StoreUnreadable(StoreUnreadableReason::from(
                error,
            )))
        }
    };
    let metadata = file
        .metadata()
        .map_err(|error| DiscoverError::StoreUnreadable(StoreUnreadableReason::from(error)))?;
    if !metadata.is_file() || metadata.len() > MAX_AUTH_FILE_BYTES {
        return Ok(Some(unusable_go_account(UnusableReason::UnparseableJson)));
    }

    let mut content = String::with_capacity(metadata.len() as usize);
    let read_result = file
        .take(MAX_AUTH_FILE_BYTES + 1)
        .read_to_string(&mut content);
    if read_result.is_err() || content.len() as u64 > MAX_AUTH_FILE_BYTES {
        return Ok(Some(unusable_go_account(UnusableReason::UnparseableJson)));
    }

    let value: Value = match serde_json::from_str(&content) {
        Ok(value) => value,
        Err(_) => return Ok(Some(unusable_go_account(UnusableReason::UnparseableJson))),
    };
    let Some(key_value) = value.pointer("/opencode-go/key") else {
        return Ok(None);
    };
    let Some(key) = key_value
        .as_str()
        .map(str::trim)
        .filter(|key| !key.is_empty())
    else {
        return Ok(Some(unusable_go_account(UnusableReason::EmptyValue)));
    };

    Ok(Some(DiscoveredAccount {
        account_key: OPENCODE_GO_ACCOUNT_KEY.to_owned(),
        // `auth.json` carries no label field at all (design §6) — always
        // `None` here; `apply_label_fallback` never fires for this kind
        // in practice since it's always alone, but doesn't need to know
        // that.
        label: None,
        credential: CredentialState::Usable(Credential::new(
            BearerToken::new(key.to_owned()),
            None,
        )),
    }))
}

fn unusable_go_account(reason: UnusableReason) -> DiscoveredAccount {
    DiscoveredAccount {
        account_key: OPENCODE_GO_ACCOUNT_KEY.to_owned(),
        label: None,
        credential: CredentialState::Unusable(reason),
    }
}

fn row_text(row: &Row<'_>, index: usize) -> Option<String> {
    match row.get_ref(index).ok()? {
        ValueRef::Text(bytes) | ValueRef::Blob(bytes) => {
            std::str::from_utf8(bytes).ok().map(str::to_owned)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::params;

    fn create_fixture_db(path: &Path) -> Connection {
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

    fn insert_row(connection: &Connection, id: &str, label: &str, value: &Value) {
        connection
            .execute(
                "INSERT INTO credential (id, integration_id, label, value) VALUES (?1, 'openai', ?2, ?3)",
                params![id, label, value.to_string()],
            )
            .unwrap();
    }

    fn credential_value(account_id: &str, access: &str, expires: i64) -> Value {
        serde_json::json!({
            "type": "oauth",
            "methodID": "oauth",
            "refresh": "refresh-secret-should-never-be-read",
            "access": access,
            "expires": expires,
            "metadata": { "accountID": account_id },
        })
    }

    fn write_auth_json(dir: &Path, body: &str) {
        std::fs::write(dir.join("auth.json"), body).unwrap();
    }

    // --- data directory resolution ---

    #[test]
    fn data_directory_precedence_and_home_expansion() {
        let both = HashMap::from([
            ("OPENCODE_DATA_DIR", " ~/custom/opencode "),
            ("XDG_DATA_HOME", "/xdg/data"),
        ]);
        let resolved = resolve_data_directory(|name| both.get(name).map(ToString::to_string));
        // `home_directory()` isn't parameterized in this port, so this test
        // proves env precedence against the real `$HOME` rather than an
        // injected one.
        let real_home = home_directory();
        assert_eq!(resolved, real_home.join("custom/opencode"));

        let xdg_only = HashMap::from([("XDG_DATA_HOME", "~/xdg")]);
        assert_eq!(
            resolve_data_directory(|name| xdg_only.get(name).map(ToString::to_string)),
            real_home.join("xdg/opencode")
        );

        assert_eq!(
            resolve_data_directory(|_| None),
            real_home.join(".local/share/opencode")
        );
    }

    // --- db discovery ---

    #[test]
    fn missing_db_file_is_empty_not_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let accounts = read_db_openai_accounts(&dir.path().join("opencode.db")).unwrap();
        assert!(accounts.is_empty());
    }

    #[test]
    fn a_healthy_row_yields_a_usable_credential_with_expiry() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("opencode.db");
        let connection = create_fixture_db(&db_path);
        insert_row(
            &connection,
            "cred-1",
            "default",
            &credential_value("account-1", "sk-access-token", 4_102_444_800_000),
        );
        drop(connection);

        let accounts = read_db_openai_accounts(&db_path).unwrap();
        assert_eq!(accounts.len(), 1);
        assert_eq!(accounts[0].account_key, "account-1");
        assert_eq!(accounts[0].label, None);
        let CredentialState::Usable(credential) = &accounts[0].credential else {
            panic!("expected usable, got {:?}", accounts[0].credential);
        };
        assert_eq!(credential.token().expose_secret(), "sk-access-token");
        assert!(credential.expires_at().is_some());
    }

    /// R7/R5's own required proof: the `refresh` field is present in the
    /// fixture's JSON but `CredentialValue` has no field for it — it must
    /// never surface anywhere reachable from the parsed result. This test
    /// doesn't just check `Debug` output (that would only prove the
    /// hand-written `Debug` impls redact it, which `provider.rs` already
    /// covers) — it proves the value never exists as data at all, by
    /// confirming the only two crate-visible ways to read a `Credential`'s
    /// secret (`token().expose_secret()`) never return the refresh string.
    #[test]
    fn refresh_token_is_never_deserialized() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("opencode.db");
        let connection = create_fixture_db(&db_path);
        insert_row(
            &connection,
            "cred-1",
            "default",
            &credential_value("account-1", "sk-access-token", 4_102_444_800_000),
        );
        drop(connection);

        let accounts = read_db_openai_accounts(&db_path).unwrap();
        let CredentialState::Usable(credential) = &accounts[0].credential else {
            panic!("expected usable");
        };
        assert_eq!(credential.token().expose_secret(), "sk-access-token");
        assert_ne!(
            credential.token().expose_secret(),
            "refresh-secret-should-never-be-read"
        );
    }

    #[test]
    fn an_empty_access_token_is_unusable_but_keeps_the_real_account_key() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("opencode.db");
        let connection = create_fixture_db(&db_path);
        insert_row(
            &connection,
            "cred-1",
            "default",
            &credential_value("account-1", "   ", 0),
        );
        drop(connection);

        let accounts = read_db_openai_accounts(&db_path).unwrap();
        assert_eq!(accounts.len(), 1);
        assert_eq!(accounts[0].account_key, "account-1");
        assert!(matches!(
            accounts[0].credential,
            CredentialState::Unusable(UnusableReason::EmptyValue)
        ));
    }

    #[test]
    fn unparseable_row_json_is_unusable_using_the_row_id_as_identity() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("opencode.db");
        let connection = create_fixture_db(&db_path);
        connection
            .execute(
                "INSERT INTO credential (id, integration_id, label, value) VALUES ('cred-bad', 'openai', 'default', 'not json')",
                [],
            )
            .unwrap();
        drop(connection);

        let accounts = read_db_openai_accounts(&db_path).unwrap();
        assert_eq!(accounts.len(), 1);
        assert_eq!(accounts[0].account_key, "cred-bad");
        assert!(matches!(
            accounts[0].credential,
            CredentialState::Unusable(UnusableReason::UnparseableJson)
        ));
    }

    #[test]
    fn a_row_missing_account_id_is_unusable_using_the_row_id_as_identity() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("opencode.db");
        let connection = create_fixture_db(&db_path);
        insert_row(
            &connection,
            "cred-1",
            "default",
            &serde_json::json!({ "access": "sk-token" }),
        );
        drop(connection);

        let accounts = read_db_openai_accounts(&db_path).unwrap();
        assert_eq!(accounts.len(), 1);
        assert_eq!(accounts[0].account_key, "cred-1");
        assert!(matches!(
            accounts[0].credential,
            CredentialState::Unusable(UnusableReason::MissingField)
        ));
    }

    #[test]
    fn ignores_non_openai_integrations() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("opencode.db");
        let connection = create_fixture_db(&db_path);
        connection
            .execute(
                "INSERT INTO credential (id, integration_id, label, value) VALUES ('cred-1', 'anthropic', 'default', ?1)",
                params![credential_value("account-1", "sk-token", 0).to_string()],
            )
            .unwrap();
        drop(connection);

        let accounts = read_db_openai_accounts(&db_path).unwrap();
        assert!(accounts.is_empty());
    }

    #[test]
    fn schema_mismatch_when_credential_table_is_missing() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("opencode.db");
        let connection = Connection::open(&db_path).unwrap();
        connection
            .execute_batch("CREATE TABLE unrelated (id TEXT);")
            .unwrap();
        drop(connection);

        let error = read_db_openai_accounts(&db_path).unwrap_err();
        assert!(matches!(
            error,
            DiscoverError::SchemaMismatch(SchemaMismatchReason::MissingField("credential"))
        ));
    }

    /// Empirical proof, same shape as `provider.rs`'s own
    /// `store_unreadable_does_not_leak_content`: opens a plaintext file
    /// (with a fake secret inside) as the credential db and confirms
    /// neither the raw `rusqlite::Error`'s `Display` nor the
    /// `DiscoverError` built from it echoes the file's content.
    #[test]
    fn sqlite_open_error_does_not_leak_content() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("opencode.db");
        let secret = "FAKE_REFRESH_TOKEN_XYZ";
        std::fs::write(&db_path, secret).unwrap();

        let error = read_db_openai_accounts(&db_path).unwrap_err();
        assert!(!error.to_string().contains(secret));
        assert!(matches!(
            error,
            DiscoverError::StoreUnreadable(StoreUnreadableReason::Sqlite(_))
        ));
    }

    // --- auth.json discovery ---

    #[test]
    fn missing_auth_json_yields_no_go_account() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(read_auth_json_go_account(dir.path()).unwrap(), None);
    }

    #[test]
    fn auth_json_without_the_opencode_go_entry_yields_no_go_account() {
        let dir = tempfile::tempdir().unwrap();
        write_auth_json(dir.path(), r#"{"$schema":"v1","other":[]}"#);
        assert_eq!(read_auth_json_go_account(dir.path()).unwrap(), None);
    }

    #[test]
    fn auth_json_yields_a_usable_go_account() {
        let dir = tempfile::tempdir().unwrap();
        write_auth_json(
            dir.path(),
            r#"{"opencode-go":{"type":"api","key":"  go-key-1  "}}"#,
        );
        let account = read_auth_json_go_account(dir.path()).unwrap().unwrap();
        assert_eq!(account.account_key, "opencode-go");
        let CredentialState::Usable(credential) = &account.credential else {
            panic!("expected usable");
        };
        assert_eq!(credential.token().expose_secret(), "go-key-1");
    }

    #[test]
    fn auth_json_with_an_empty_go_key_is_unusable_not_dropped() {
        let dir = tempfile::tempdir().unwrap();
        write_auth_json(dir.path(), r#"{"opencode-go":{"type":"api","key":"  "}}"#);
        let account = read_auth_json_go_account(dir.path()).unwrap().unwrap();
        assert_eq!(account.account_key, "opencode-go");
        assert!(matches!(
            account.credential,
            CredentialState::Unusable(UnusableReason::EmptyValue)
        ));
    }

    #[test]
    fn corrupt_auth_json_is_unusable_not_a_discover_error() {
        let dir = tempfile::tempdir().unwrap();
        write_auth_json(dir.path(), "not json");
        let account = read_auth_json_go_account(dir.path()).unwrap().unwrap();
        assert_eq!(account.account_key, "opencode-go");
        assert!(matches!(
            account.credential,
            CredentialState::Unusable(UnusableReason::UnparseableJson)
        ));
    }

    // --- merge precedence ---

    /// The db-wins half of the merge precedence, proven directly against
    /// the merge function rather than by fabricating a real db row that
    /// today's `integration_id = 'openai'`-scoped query could never
    /// actually produce for this kind — see [`merge_prefer_db`]'s own doc
    /// comment for why the query and the merge are tested at different
    /// levels.
    #[test]
    fn merge_prefers_the_first_sources_kind_over_the_seconds() {
        let db_account = DiscoveredAccount {
            account_key: "from-db".to_string(),
            label: None,
            credential: CredentialState::Unusable(UnusableReason::EmptyValue),
        };
        let file_account = DiscoveredAccount {
            account_key: "from-file".to_string(),
            label: None,
            credential: CredentialState::Unusable(UnusableReason::EmptyValue),
        };

        let mut db: HashMap<&'static str, Vec<DiscoveredAccount>> = HashMap::new();
        db.insert(KIND_OPENCODE_GO, vec![db_account]);
        merge_prefer_db(&mut db, vec![(KIND_OPENCODE_GO, vec![file_account])]);

        assert_eq!(db[KIND_OPENCODE_GO].len(), 1);
        assert_eq!(db[KIND_OPENCODE_GO][0].account_key, "from-db");
    }

    #[test]
    fn merge_falls_back_to_the_second_source_when_the_first_has_no_row_for_that_kind() {
        let file_account = DiscoveredAccount {
            account_key: "from-file".to_string(),
            label: None,
            credential: CredentialState::Unusable(UnusableReason::EmptyValue),
        };
        let mut db: HashMap<&'static str, Vec<DiscoveredAccount>> = HashMap::new();
        merge_prefer_db(&mut db, vec![(KIND_OPENCODE_GO, vec![file_account])]);

        assert_eq!(db[KIND_OPENCODE_GO][0].account_key, "from-file");
    }

    /// End-to-end `discover()`: db has only an `openai` row, `auth.json`
    /// has the go key — the realistic "auth.json fallback" case (today's
    /// only reachable one, since the db query can't produce a
    /// `KIND_OPENCODE_GO` row on its own).
    #[test]
    fn discover_merges_db_openai_accounts_with_the_auth_json_go_account() {
        let dir = tempfile::tempdir().unwrap();
        let connection = create_fixture_db(&dir.path().join("opencode.db"));
        insert_row(
            &connection,
            "cred-1",
            "default",
            &credential_value("account-1", "sk-token", 0),
        );
        drop(connection);
        write_auth_json(
            dir.path(),
            r#"{"opencode-go":{"type":"api","key":"go-key"}}"#,
        );

        let rows = discover(dir.path()).unwrap();
        assert_eq!(rows.len(), 2);
        assert!(rows
            .iter()
            .any(|row| row.kind == KIND_OPENAI && row.account.account_key == "account-1"));
        assert!(rows
            .iter()
            .any(|row| row.kind == KIND_OPENCODE_GO && row.account.account_key == "opencode-go"));
    }

    #[test]
    fn label_fallback_applies_only_when_more_than_one_account_shares_a_kind() {
        let dir = tempfile::tempdir().unwrap();
        let connection = create_fixture_db(&dir.path().join("opencode.db"));
        insert_row(
            &connection,
            "cred-1",
            "default",
            &credential_value("account-1", "sk-token-1", 0),
        );
        insert_row(
            &connection,
            "cred-2",
            "default",
            &credential_value("account-2", "sk-token-2", 0),
        );
        drop(connection);

        let rows = discover(dir.path()).unwrap();
        let openai_rows: Vec<_> = rows.iter().filter(|row| row.kind == KIND_OPENAI).collect();
        assert_eq!(openai_rows.len(), 2);
        for row in openai_rows {
            assert_eq!(
                row.account.label.as_deref(),
                Some(row.account.account_key.as_str())
            );
        }
    }
}
