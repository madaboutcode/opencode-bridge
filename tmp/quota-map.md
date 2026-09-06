# OpenQuota Database Map

## 1. Database Path

- **Path**: `/Users/ajeesh/Library/Application Support/io.github.deviffyy.openquota/openquota.db`
- **Exists**: Yes (174M, last modified Sep 6 09:20)

## 2. Raw provider_snapshots Data

Codex rows only (full payload with `usage` truncated for brevity):

```
codex|2026-09-06T03:55:26.557985+00:00|{"providerId":"codex","plan":"Plus","quotas":[{"id":"session","label":"Session","usedPercent":0.0,"resetsAt":"2026-09-06T08:55:27Z","periodSeconds":18000,"format":"percent","usedValue":null,"limitValue":null,"estimated":false},{"id":"weekly","label":"Weekly","usedPercent":17.0,"resetsAt":"2026-09-10T16:21:35Z","periodSeconds":604800,"format":"percent","usedValue":null,"limitValue":null,"estimated":false}],"valueMetrics":[{"id":"rateLimitResets","label":"Rate Limit Resets","values":[{"number":2.0,"kind":"count","label":"available","estimated":false}],"expiriesAt":["2026-10-04T02:02:24.170546Z","2026-10-04T22:13:17.988664Z"]},{"id":"credits","label":"Extra Usage","values":[{"number":0.0,"kind":"dollars","estimated":true},{"number":0.0,"kind":"count","label":"credits","estimated":false}],"expiriesAt":[]}],"statusMetrics":[],"notices":[],"usage":{"today":null,"yesterday":null,"last30Days":null,"daily":[],"unknownModels":[]},"warnings":[],"refreshedAt":"2026-09-06T03:55:26.557985Z"}

codex@a53ea916|2026-09-06T03:55:26.558008+00:00|{"providerId":"codex@a53ea916","plan":"Plus","quotas":[{"id":"session","label":"Session","usedPercent":0.0,"resetsAt":"2026-09-06T08:55:27Z","periodSeconds":18000,"format":"percent","usedValue":null,"limitValue":null,"estimated":false},{"id":"weekly","label":"Weekly","usedPercent":58.0,"resetsAt":"2026-09-09T04:14:48Z","periodSeconds":604800,"format":"percent","usedValue":null,"limitValue":null,"estimated":false}],"valueMetrics":[{"id":"rateLimitResets","label":"Rate Limit Resets","values":[{"number":2.0,"kind":"count","label":"available","estimated":false}],"expiriesAt":[]},{"id":"credits","label":"Extra Usage","values":[{"number":0.0,"kind":"dollars","estimated":true},{"number":0.0,"kind":"count","label":"credits","estimated":false}],"expiriesAt":[]}],"statusMetrics":[],"notices":[],"usage":{"today":null,"yesterday":null,"last30Days":null,"daily":[],"unknownModels":[]},"warnings":[],"refreshedAt":"2026-09-06T03:55:26.558008Z"}
```

For comparison, claude row (session window has `resetsAt: null`):

```
claude|2026-09-06T03:50:17.031382+00:00|{"providerId":"claude","plan":"Max 5x","quotas":[{"id":"session","label":"Session","usedPercent":0.0,"resetsAt":null,"periodSeconds":18000,"format":"percent","usedValue":null,"limitValue":null,"estimated":false},{"id":"weekly","label":"Weekly","usedPercent":28.0,"resetsAt":"2026-09-07T08:00:00.420178Z","periodSeconds":604800,"format":"percent","usedValue":null,"limitValue":null,"estimated":false},{"id":"fable","label":"Fable","usedPercent":9.0,"resetsAt":"2026-09-07T08:00:00.420374Z","periodSeconds":604800,"format":"percent","usedValue":null,"limitValue":null,"estimated":false}],...}
```

## 3. Schema and Other Tables

### Full Schema

```sql
CREATE TABLE provider_snapshots (
    provider_id TEXT PRIMARY KEY,
    payload TEXT NOT NULL,
    refreshed_at TEXT NOT NULL,
    identity_key TEXT
);

CREATE TABLE daily_usage (
    provider_id TEXT NOT NULL,
    date TEXT NOT NULL,
    tokens INTEGER NOT NULL,
    estimated_cost_usd REAL,
    estimate_complete INTEGER NOT NULL,
    PRIMARY KEY(provider_id, date)
);

CREATE TABLE log_file_cache (
    provider_id TEXT NOT NULL,
    path TEXT NOT NULL,
    size INTEGER NOT NULL,
    modified_nanos INTEGER NOT NULL,
    events_json TEXT NOT NULL,
    PRIMARY KEY(provider_id, path)
);

CREATE TABLE app_settings (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    payload TEXT NOT NULL
);

CREATE TABLE panel_state (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    height INTEGER NOT NULL
);

CREATE TABLE provider_environment (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    payload TEXT NOT NULL
);

CREATE TABLE provider_account_records (
    provider_family TEXT NOT NULL,
    identity_key TEXT NOT NULL,
    provider_id TEXT NOT NULL,
    payload TEXT NOT NULL,
    PRIMARY KEY(provider_family, identity_key),
    UNIQUE(provider_family, provider_id)
);
```

### Tables with Account Labels

#### provider_account_records — Account labels by provider family

All rows:

```
claude|c9e60f94a77fe9943c483c441b3329f1ba8dca2a40c2ed1789e9b309ec3c1a88|claude|{"label":"claude2@dwemerium.com (Little Luck)"}
codex|6ea557ce61be7c398be156c83d82e047648f0a83d7a5c123afe574178e81b97a|codex|{}
codex|a53ea916fb4d551d757d4a4e60f9ae00259e670e443c31075bfa8c206f155262|codex@a53ea916|{}
```

**Note**: Codex accounts have empty label payloads — no user-facing account name is set in OpenQuota's UI for either account.

#### daily_usage — Token usage by date

Sample row for codex:

```
codex|2026-09-06|0|0.0|1
codex|2026-09-05|0|0.0|1
```

(Empty token counts — codex not used those days on this machine)

## 4. quota_dump Example Output

```
db: /Users/ajeesh/Library/Application Support/io.github.deviffyy.openquota/openquota.db
claude           plan=Max 5x     session%=0%    session_resets=-               weekly%=28%   weekly_resets=1788768000420
codex            plan=Plus       session%=0%    session_resets=1788684927000   weekly%=17%   weekly_resets=1789057295000
opencode         plan=Go         session%=0%    session_resets=1788684928043   weekly%=100%  weekly_resets=1788739200043
codex@a53ea916   plan=Plus       session%=0%    session_resets=1788684927000   weekly%=58%   weekly_resets=1788927288000
```

**Interpretation**: `session_resets=-` for claude means `resets_at_ms: None` (null in the JSON); the other columns show epoch milliseconds.

## 5. OpenQuota Source Location

- **Repo path**: `/Users/ajeesh/ws/OpenQuota`
- **Writes provider_snapshots**: `src-tauri/src/storage.rs:174`
- **Payload struct**: `src-tauri/src/models.rs:193` — `pub struct ProviderSnapshot`
- **QuotaWindow struct**: `src-tauri/src/models.rs:34`

### ProviderSnapshot struct (models.rs:193)

```rust
pub struct ProviderSnapshot {
    pub provider_id: String,
    pub plan: Option<String>,
    pub quotas: Vec<QuotaWindow>,
    pub value_metrics: Vec<ValueMetric>,
    pub status_metrics: Vec<StatusMetric>,
    pub notices: Vec<ProviderNotice>,
    pub usage: UsageHistory,
    pub warnings: Vec<String>,
    pub refreshed_at: DateTime<Utc>,
}
```

### QuotaWindow struct (models.rs:34)

```rust
pub struct QuotaWindow {
    pub id: String,
    pub label: String,
    pub used_percent: f64,
    pub resets_at: Option<DateTime<Utc>>,
    pub period_seconds: u64,
    pub format: QuotaFormat,
    pub used_value: Option<f64>,
    pub limit_value: Option<f64>,
    pub unit: Option<String>,
    pub estimated: bool,
    pub source_note: Option<String>,
}
```

### INSERT statement (storage.rs:165–196)

`save_snapshot_for_identity()` serializes `ProviderSnapshot` to JSON and executes:

```sql
INSERT INTO provider_snapshots(provider_id, payload, refreshed_at, identity_key)
  VALUES (?1, ?2, ?3, ?4)
  ON CONFLICT(provider_id) DO UPDATE SET
    payload = excluded.payload,
    refreshed_at = excluded.refreshed_at,
    identity_key = excluded.identity_key
```

Parameters: `snapshot.provider_id`, `payload` (serialized JSON), `snapshot.refreshed_at.to_rfc3339()`, `identity_key` (optional).

---

## Additional: Token/Auth Field References in OpenQuota Source

### refresh_token / refreshToken / expires / expiry

- **logging.rs:460** — `r"(?i)\b(access_token|refresh_token|api_key|...account_id)=([^\s,;&]+)"` — redaction regex for logs
- **logging.rs:493** — `r#"(?i)"(...token|refresh_token|secret|...refreshToken|...accountId|...)"\s*:\s*"([^"]*)""#` — JSON secret redaction
- **storage.rs:555** — `assert!(!database.contains("refresh_token"))` — verifies no token in serialized DB snapshot
- **providers/cursor/client.rs:94** — `pub fn refresh_token(&self, refresh_token: &str)` — refresh flow method
- **providers/cursor/auth.rs:13** — `const REFRESH_TOKEN_KEY: &str = "cursorAuth/refreshToken"` — keychain storage key
- **providers/cursor/auth.rs:28** — `pub refresh_token: Option<String>` — auth state field
- **providers/cursor/auth.rs:49** — `.is_none_or(|expires| expires - now <= Duration::minutes(REFRESH_BUFFER_MINUTES))` — expiry check
- **providers/codex/mapper.rs:262** — `.filter_map(|credit| parse_expiry(credit.get("expires_at")))` — credit expiry parse
- **providers/codex/mapper.rs:326** — `fn parse_expiry(value: Option<&Value>) -> Option<DateTime<Utc>>` — expiry parsing
- **providers/claude/auth.rs:19** — `pub refresh_token: Option<String>` — claude auth state field

### Account Label / Display Fields in Codex Provider

- **providers/codex/client.rs:77, 86** — `account_id: Option<&str>` parameter; `request.header("ChatGPT-Account-Id", account_id)`
- **providers/codex/client.rs:115, 125–126** — same `ChatGPT-Account-Id` header in API calls
- **providers/codex/accounts.rs:158–167** — `fn account_name_for(account: &opencode_credentials::OpenCodeOpenAiAccount)` — label selection logic:
  ```rust
  account
      .account_label        // <- OpenQuota's own label field (user-set)
      .as_deref()
      .or(account.display_email.as_deref())
      .map(str::trim)
      .filter(|value| !value.is_empty())
      .map(str::to_owned)
      .unwrap_or_else(|| truncate_account_id(&account.chatgpt_account_id))
  ```
  Priority: `account_label` > `display_email` > truncated `chatgpt_account_id`

- **providers/codex/accounts.rs:196–201** — `fn truncate_account_id(chatgpt_account_id: &str)` — fallback when no label/email
- **providers/codex/accounts.rs:364** — `fn jwt_with_email(email: &str)` — example: `"email": email` in JWT parsing
- **providers/codex/accounts.rs:375, 393, 415** — `account_id: &str` parameter threaded through credential lookup
- **providers/codex/accounts.rs:451–461** — credential discovery iterates `(id, account_id, access_token, time_created)`

### Key Finding

Codex provider **fetches and uses** `account_label` and `display_email` fields from OpenCode's credential store, and has a `chatgpt_account_id` (the "account identifier" the team lead asked about). However, **the dashboard's quota band does not render any of these**:

- The `ProviderSnapshot` payload in the database has only `provider_id` (with optional `@hash` suffix for account disambiguation)
- Dashboard uses `provider_id` split on `@` to get `provider` name, then numbers duplicates (codex → codex 2) in first-seen order
- The `account_label`, `display_email`, and full `chatgpt_account_id` exist in OpenQuota but are not written to the `provider_snapshots` payload that the dashboard reads
- `provider_account_records` table stores `identity_key` + `payload` (with optional `label` field), but dashboard never reads this table

**End of database map.**
