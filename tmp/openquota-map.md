# OpenQuota Label and Token Refresh Map

## 1. Repo State

**Branch:** main  
**Remote:** origin → git@github.com:madaboutcode/OpenQuota.git  
**Recent commits:**
- c0ce6f6 feat: support multiple Codex accounts
- 67cce34 Let Claude CLI own token refresh

**Status:** 2 untracked plan/handoff files, tmp/ directory, package-lock.json

---

## 2. Label Write Path

### Claude: Label is written with account name

**Write function:** `src-tauri/src/storage.rs:save_provider_account_record()` (lines ~268–283)
```rust
pub fn save_provider_account_record(
    &self,
    provider_family: &str,
    identity_key: &str,
    provider_id: &str,
    payload: &str,
) -> Result<(), StorageError> {
    self.connection()?.execute(
        "INSERT INTO provider_account_records(
           provider_family, identity_key, provider_id, payload
         ) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(provider_family, identity_key) DO UPDATE SET
           provider_id = excluded.provider_id,
           payload = excluded.payload",
        params![provider_family, identity_key, provider_id, payload],
    )?;
```

**Struct serialized:** `StoredClaudeAccountPayload` (src-tauri/src/providers/claude/accounts.rs:34–37)
```rust
#[derive(Debug, Serialize, Deserialize)]
struct StoredClaudeAccountPayload {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    label: Option<String>,
}
```

**Claude label set at:** src-tauri/src/providers/claude/accounts.rs:196–201 (reconcile_account)
```rust
let payload = serde_json::to_string(&StoredClaudeAccountPayload {
    label: reconciled.label.clone(),
})?;
storage.save_provider_account_record(
    "claude",
    &reconciled.identity,
    &reconciled.id,
    &payload,
)?;
```

**Claude label source:** src-tauri/src/providers/claude/accounts.rs:174–176 (prioritizes discovered label, then stored label)
```rust
let label = account
    .label
    .or_else(|| record.and_then(|record| record.label.clone()));
```

### Codex: Both Own and OpenCode2 save empty payload `"{}"`

**Own account:** src-tauri/src/providers/mod.rs:41–60 (remember_default_account)
```rust
pub fn remember_default_account(
    storage: &crate::storage::Storage,
    family: &str,
    identity: &str,
) -> Result<(), crate::storage::StorageError> {
    let records = storage.load_provider_account_records(family)?;
    if records
        .iter()
        .any(|(known_identity, provider_id, _)| known_identity == identity && provider_id == family)
    {
        return Ok(());
    }
    if records
        .iter()
        .any(|(known_identity, provider_id, _)| known_identity == identity || provider_id == family)
    {
        return Ok(());
    }
    storage.save_provider_account_record(family, identity, family, "{}")
}
```
Called from: src-tauri/src/providers/codex/accounts.rs:62–63 (discover)

**OpenCode2 account:** src-tauri/src/providers/codex/accounts.rs:241 (reconcile_opencode2_accounts)
```rust
storage.save_provider_account_record(FAMILY, &candidate.identity, &id, "{}")?;
```
Called from: src-tauri/src/providers/codex/accounts.rs:83 (discover)

**Why empty:** Codex does not use provider_account_records for label storage. It stores the account name directly in the `CodexAccount` struct's `account_name` field (src-tauri/src/providers/codex/accounts.rs:26–27):
```rust
pub(super) struct CodexAccount {
    pub id: String,
    pub account_name: Option<String>,
    pub identity: String,
    pub source: CodexCredentialSource,
}
```
The `account_name` is populated from OpenCode2's credential table label (line 160, via `account_name_for()` at line 143–150).

---

## 3. OpenCode Credentials Crate

**Location:** `src-tauri/src/providers/opencode/` (module at src-tauri/src/providers/opencode/mod.rs)
- Workspace member: no separate Cargo.toml; part of src-tauri

**Struct definition** (src-tauri/src/providers/opencode/credentials.rs:10–16):
```rust
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OpenCodeOpenAiAccount {
    pub credential_id: String,
    pub chatgpt_account_id: String,
    pub access_token: String,
    pub account_label: Option<String>,
    pub display_email: Option<String>,
}
```

**account_label population** (src-tauri/src/providers/opencode/credentials.rs:332):
- Comes from the `credential` table's `label` column
- SQL query: src-tauri/src/providers/opencode/credentials.rs:137
```sql
SELECT id, label, value, time_created FROM credential 
WHERE integration_id = 'openai' ORDER BY id ASC
```
- Parsed at line 332 via `usable_account_label(raw_label)` (lines 337–342):
```rust
fn usable_account_label(raw_label: Option<&str>) -> Option<String> {
    let label = raw_label?.trim();
    if label.is_empty() || label.eq_ignore_ascii_case("default") {
        None
```
- Source file: `~/.opencode/opencode.db` (OpenCodePaths::standard_database_file())

**display_email population** (src-tauri/src/providers/opencode/credentials.rs:319–326):
- Extracted from the `access_token`'s JWT payload claim `https://api.openai.com/profile/email`
```rust
let display_email = jwt_payload(&access_token).and_then(|payload| {
    payload
        .pointer("/https:~1~1api.openai.com~1profile/email")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|email| !email.is_empty())
        .map(str::to_owned)
});
```

---

## 4. Token Refresh Flows

### Claude Provider

**Refresh check:** src-tauri/src/providers/claude/auth.rs:111–114 (needs_refresh)
```rust
pub fn needs_refresh(&self, now_millis: i64) -> bool {
    self.oauth
        .expires_at
        .is_some_and(|expires| expires - now_millis as f64 <= 5.0 * 60.0 * 1000.0)
}
```
**Refresh buffer:** 5 minutes (5.0 * 60.0 * 1000.0 millis)

**Refresh mechanism:** src-tauri/src/providers/claude/mod.rs:765–788 (refresh_credential)
- Delegates to `auth::refresh_via_cli()` to launch Claude CLI
- Reloads credentials via `auth::reload_after_cli_refresh()`
- No HTTP OAuth refresh call — Claude CLI owns the refresh token rotation

**When expired, doesn't refresh:** src-tauri/src/providers/claude/mod.rs:480–492
```rust
if credential.needs_refresh(now.timestamp_millis()) {
    let previous_fingerprint = credential.fingerprint();
    if self.refresh_attempts_exhausted(previous_fingerprint) {
        crate::app_debug!(
            "auth:claude",
            "skipping proactive claude CLI launch; already failed {} times for this credential",
            MAX_CONSECUTIVE_REFRESH_FAILURES
        );
    } else {
        // attempt refresh...
    }
}
```
**Branch when skipped:** Continues with the current token (if valid); credential may be stale. No explicit error branch; token validity checked on next API call.

---

### Codex Provider (Own account)

**Refresh check:** src-tauri/src/providers/codex/auth.rs:126–134 (needs_refresh)
```rust
pub fn needs_refresh(&self, now: DateTime<Utc>) -> bool {
    if let Some(expiry) = jwt_expiry(&self.access_token) {
        return expiry.signed_duration_since(now).num_seconds()
            <= REFRESH_WINDOW.as_secs() as i64;
    }
    self.last_refresh
        .as_deref()
        .and_then(|value| DateTime::parse_from_rfc3339(value).ok())
        .is_some_and(|date| now.signed_duration_since(date.to_utc()).num_days() > 8)
}
```
**Refresh buffer:** 5 minutes (REFRESH_WINDOW at src-tauri/src/providers/codex/auth.rs:15)
```rust
const REFRESH_WINDOW: Duration = Duration::from_secs(5 * 60);
```

**Refresh HTTP call:** src-tauri/src/providers/codex/client.rs:195–208 (refresh_token)
```rust
pub fn refresh_token(&self, refresh_token: &str) -> Result<TokenRefresh, CodexError> {
    crate::app_info!("auth:codex", "token refresh attempt");
    let response = crate::http::post::<TokenRefresh>(
        "token-refresh",
        "https://auth.openai.com/oauth/token",
        &[
            ("grant_type", "refresh_token"),
            ("client_id", CLIENT_ID),
            ("refresh_token", refresh_token),
        ],
```

**Refreshed credentials write:** src-tauri/src/providers/codex/auth.rs:137–157 (update_and_save_if_current)
- Calls `self.save()` to persist to keychain/file (lines 147–157):
```rust
if let Err(error) = auth.update_and_save_if_current(...) {
    if matches!(error, CodexError::AccountChanged) {
        return Err(error);
    }
    crate::app_error!(
        "auth:codex",
        "failed to persist rotated credentials; using them for this session only"
    );
    warnings.push(
        "The refreshed Codex login is active for this session but could not be saved."
            .into(),
    );
}
```

**When token expired, doesn't refresh:** src-tauri/src/providers/codex/mod.rs:356–362 (refresh_candidate)
- Checks `auth.needs_refresh(now)`, calls `refresh_access_token()`
- If no refresh token: src-tauri/src/providers/codex/mod.rs:423 returns `CodexError::TokenExpired`
```rust
let refresh_token = auth
    .refresh_token
    .as_deref()
    .filter(|value| !value.is_empty())
    .ok_or(CodexError::TokenExpired)?;
```
- If refresh fails: error is caught and re-raised (CodexError::SessionExpired or CodexError::TokenExpired)
- Error branch: src-tauri/src/providers/codex/mod.rs:320 (find_current_candidate) catches these errors and tries next candidate

---

### Codex Provider (OpenCode2-sourced account)

**Refresh:** NOT PERFORMED. OpenQuota does not refresh OpenCode2 credentials.

**Token expiry check:** src-tauri/src/providers/codex/mod.rs:470 (snapshot_for_live_account)
```rust
if is_opencode2_credential_expired(&account.access_token, now) {
    return Err(CodexError::TokenExpired);
}
```

**No refresh branch (comment at line 476–480):**
```rust
// map_usage() already maps a 401/403 status to CodexError::TokenExpired — exactly the
// outcome the "server-side revocation" Pre-Decision wants for a token that `is_expired()`
// considered valid. No separate 401 branch is needed here: reusing this existing mapping
// is what keeps this from falling into the Own-path retry/refresh behavior, since nothing
// here ever calls `refresh_access_token`.
```

---

### Cursor Provider

**Refresh check:** src-tauri/src/providers/cursor/auth.rs:45–49 (needs_refresh)
```rust
pub fn needs_refresh(&self, now: DateTime<Utc>) -> bool {
    self.access_token_expires_at
        .is_none_or(|expires| expires - now <= Duration::minutes(REFRESH_BUFFER_MINUTES))
}
```
**Refresh buffer:** 5 minutes (REFRESH_BUFFER_MINUTES at src-tauri/src/providers/cursor/auth.rs:17)
```rust
const REFRESH_BUFFER_MINUTES: i64 = 5;
```

**Refresh HTTP call:** src-tauri/src/providers/cursor/client.rs:94–105 (refresh_token)
```rust
pub fn refresh_token(&self, refresh_token: &str) -> Result<CursorResponse, CursorError> {
    crate::app_info!("auth:cursor", "token refresh attempt");
    let response = crate::http::post_json::<CursorResponse>(
        "token-refresh",
        "https://api2.cursor.sh/oauth/token",
        &json!({
            "grant_type": "refresh_token",
            "client_id": self.client_id.clone(),
            "refresh_token": refresh_token,
        }),
```

**Refreshed credentials write:** src-tauri/src/providers/cursor/mod.rs:304–310 (refresh_access_token)
```rust
if let Some(access_token) = access_token {
    if auth.save_access_token(access_token.clone()).is_err() {
        auth.access_token = Some(access_token.clone());
        crate::app_error!(
            "auth:cursor",
            "failed to persist rotated access token; using it for this session only"
        );
    }
    crate::app_info!("auth:cursor", "token refresh succeeded");
    return Ok(Some(access_token));
}
```
Saves to keychain (CursorAuthState::save_access_token at src-tauri/src/providers/cursor/auth.rs)

**When token expired, doesn't refresh:** src-tauri/src/providers/cursor/mod.rs:179–190 (refresh_with_auth)
```rust
if auth.needs_refresh(now) {
    match self.refresh_access_token(&mut auth) {
        Ok(Some(_)) => {}
        Ok(None) if auth.access_token.is_none() => return Err(CursorError::NotLoggedIn),
        Err(error) if auth.access_token.is_none() => return Err(error),
        Ok(None) | Err(_) => {}
    }
}
```
**Branch when skipped:** If refresh fails (Ok(None)) or errors and there's an existing token, uses the stale token. Only returns error if no access_token at all.

---

### OpenCode Provider

No explicit token refresh. Reads local credential data from OpenCode2 database; delegates refresh to OpenCode Go or OpenCode CLI.

---

## 5. Test Coverage

### Claude refresh/expiry tests:
- `fn refresh_command_propagates_the_scope_config_dir_as_environment_only()` (claude/auth.rs)
- `fn reload_after_cli_refresh_finds_the_matching_source_and_ignores_others()` (claude/auth.rs)
- `fn reload_after_cli_refresh_returns_none_when_the_source_disappears()` (claude/auth.rs)
- `fn credential_fingerprint_covers_the_complete_token_pair()` (claude/auth.rs)
- `fn default_account_keeps_its_last_descriptive_label()` (claude/accounts.rs)

### Codex refresh/expiry tests:
- `fn jwt_expiry_controls_refresh_window()` (codex/auth.rs)
- `fn refreshed_tokens_do_not_overwrite_credentials_changed_during_refresh()` (codex/auth.rs)

### Codex label tests:
- (None found; `account_name` stored directly in struct, not in provider_account_records payload)

### Cursor refresh tests:
- `fn missing_or_near_expiry_jwt_needs_refresh()` (cursor/auth.rs)
- `fn provider_keeps_a_refreshed_token_in_memory_without_a_visible_save_warning()` (cursor/mod.rs)
- `fn sqlite_values_are_parameterized_and_refreshed_token_is_saved()` (cursor/auth.rs)

### OpenCode2 credential expiry tests:
- (None found; test coverage appears to focus on discovery and parsing, not refresh)

---

## Summary

**Labels:** Claude persists `label` (Optional[String]) via StoredClaudeAccountPayload to provider_account_records. Codex ignores provider_account_records label field entirely (stores as "{}" empty JSON); account names live in the CodexAccount struct and are sourced from OpenCode2's credential.label column.

**Claude refresh:** CLI-owned, no HTTP call; 5-min buffer; skips if already failed MAX_CONSECUTIVE_REFRESH_FAILURES times.

**Codex Own refresh:** HTTP POST to https://auth.openai.com/oauth/token with grant_type=refresh_token; 5-min buffer; persists to keychain; returns TokenExpired if no refresh_token.

**Codex OpenCode2 refresh:** NOT PERFORMED — token checked for expiry, error returned without retry.

**Cursor refresh:** HTTP POST to https://api2.cursor.sh/oauth/token; 5-min buffer; persists to keychain; uses stale token if refresh fails.
