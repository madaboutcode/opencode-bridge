# OpenQuota Data Source Reconnaissance Report

## 1. Stack and Data-Fetching Architecture

**Language/Stack:** Tauri + TypeScript/Svelte frontend, Rust backend (src-tauri)

**Main Data-Fetching Entry Points:**
- Frontend: `/Users/ajeesh/ws/OpenQuota/src/lib/backend.ts` (Tauri IPC layer)
  - `refreshUsage()` - fetches all enabled providers
  - `refreshProviderUsage(providerId)` - fetches single provider
  
- Backend commands: `/Users/ajeesh/ws/OpenQuota/src-tauri/src/commands/usage.rs`
  - Maps to Rust service layer via IPC

- Refresh Loop: `/Users/ajeesh/ws/OpenQuota/src-tauri/src/refresh_loop.rs`
  - Spawns async loop that calls `service.refresh_all_with_progress()`
  - Runs every 5 minutes (REFRESH_INTERVAL = 300 seconds)
  - Failure retry backoff: 60 seconds
  - Data marked stale after 10 minutes without refresh

---

## 2. Claude Code Quotas

**API Source:** HTTP API (OAuth)

**Endpoint:** `https://api.anthropic.com/api/oauth/usage`
- Method: GET
- Auth: Bearer token (from Claude OAuth access_token)
- Custom headers:
  - `Accept: application/json`
  - `anthropic-beta: oauth-2025-04-20`
  - `User-Agent: claude-code/2.1.69`

**Response Fields Used:** (from `/Users/ajeesh/ws/OpenQuota/src-tauri/src/providers/claude/mapper.rs:18`)

- `five_hour.utilization` → Session quota % (5-hour window)
- `five_hour.resets_at` → Session reset timestamp (RFC3339 or milliseconds)
- `seven_day.utilization` → Weekly quota % (7-day window)
- `seven_day.resets_at` → Weekly reset timestamp
- `seven_day_sonnet.utilization` → Sonnet-only weekly % (separate model limit)
- `seven_day_sonnet.resets_at` → Sonnet weekly reset
- `limits[].kind == "weekly_scoped"` + `limits[].scope.model.display_name == "Fable"` → Fable model weekly limit
- `limits[].percent` → Fable limit utilization %
- `limits[].resets_at` → Fable limit reset
- `extra_usage.is_enabled` → Whether extra credits are enabled
- `extra_usage.used_credits` → Extra credits spent (in cents, divide by 100 for USD)
- `extra_usage.monthly_limit` → Monthly cap in cents (or null for uncapped)
- `subscription_type` → Subscription tier (e.g., "pro", used for plan display)
- `rate_limit_tier` → Rate tier string (e.g., "default_5x", appended to plan)

**Percent Computation:**
- Directly from `utilization` field (already 0–100 scale)
- Clamped to 0–100 range
- Ignored if non-finite

**Reset Timestamp Parsing:**
- RFC3339 date string → DateTime<Utc>
- Fallback to ISO format without timezone: `YYYY-MM-DDTHH:MM:SS.ffffff`
- Fallback to Unix seconds/milliseconds (detects threshold at 10 billion)

**Quota Windows:**
1. Session (id: "session", label: "Session", period: 18000s / 5 hours)
2. Weekly (id: "weekly", label: "Weekly", period: 604800s / 7 days)
3. Sonnet (id: "sonnet", label: "Sonnet", period: 604800s / 7 days) — if present in response
4. Fable (id: "fable", label: "Fable", period: 604800s / 7 days) — if scoped limit exists
5. Extra Usage (id: "extra", label: "Extra Usage", period: 0s) — if enabled and has limit; otherwise becomes a value metric

**Rate Limit Handling:**
- Reads `retry-after` response header (in seconds or RFC2822 date)
- Stored in `rate_limited_until` Mutex, checked before subsequent requests
- No explicit polling restriction enforced in response headers; OpenQuota respects global 5-minute refresh interval

**Code References:**
- Client: `/Users/ajeesh/ws/OpenQuota/src-tauri/src/providers/claude/client.rs:28-56` (fetch_usage)
- Mapper: `/Users/ajeesh/ws/OpenQuota/src-tauri/src/providers/claude/mapper.rs:18-108` (map_usage)
- OAuth config: `/Users/ajeesh/ws/OpenQuota/src-tauri/src/providers/claude/auth.rs:413-417`

---

## 3. OpenCode / Codex Quotas

### 3A. OpenCode (OpenCode Go)

**Primary Source:** HTTP API (OAuth)

**Endpoint:** `https://opencode.ai/zen/go/v1/usage`
- Method: GET
- Auth: Bearer token (API key from OpenCode Go)
- Custom headers:
  - `Accept: application/json`
  - `User-Agent: OpenQuota/{version}`

**Response Fields Used:** (from `/Users/ajeesh/ws/OpenQuota/src-tauri/src/providers/opencode/mapper.rs:27-40`)

```
{
  "usage": {
    "rolling": {
      "percent": <0–100>,
      "resetsAt": "RFC3339 timestamp",
      "status": "ok" | "rate-limited"
    },
    "weekly": {
      "percent": <0–100>,
      "resetsAt": "RFC3339 timestamp",
      "status": "ok" | "rate-limited"
    },
    "monthly": {
      "percent": <0–100>,
      "resetsAt": "RFC3339 timestamp",
      "status": "ok" | "rate-limited"
    }
  }
}
```

**Percent Computation:**
- Directly from `usage.rolling.percent`, `usage.weekly.percent`, `usage.monthly.percent`
- Already 0–100 scale, clamped to 0–100

**Quota Windows:**
1. Session (id: "session", label: "Session", period: 18000s / 5 hours) — from `rolling`
2. Weekly (id: "weekly", label: "Weekly", period: 604800s / 7 days) — from `weekly`
3. Monthly (id: "monthly", label: "Monthly", period: 0s) — from `monthly`

**Authentication Credentials:**
- Stored in: `~/.local/share/opencode/auth.json` (or custom OPENCODE_DATA_DIR)
- Credential location in file: `auth.json.opencode-go.key`
- Note: No credential values printed; see field location only

**Code References:**
- Client: `/Users/ajeesh/ws/OpenQuota/src-tauri/src/providers/opencode/client.rs:38-51` (fetch_go_usage)
- Mapper: `/Users/ajeesh/ws/OpenQuota/src-tauri/src/providers/opencode/mapper.rs:12-40` (map_go_usage)
- Paths: `/Users/ajeesh/ws/OpenQuota/src-tauri/src/providers/opencode/paths.rs:23-35`

### 3B. OpenCode Local Database (Fallback)

**Secondary Source:** SQLite database (local usage tracking)

**Database Path:**
- Default: `~/.local/share/opencode/opencode.db` (or custom OPENCODE_DATA_DIR or XDG_DATA_HOME)
- Also checks for: `opencode-next.db` (next channel)
- Order: OPENCODE_DATA_DIR env var → XDG_DATA_HOME/opencode → ~/.local/share/opencode

**Tables and Schema:** (from `/Users/ajeesh/ws/OpenQuota/src-tauri/src/providers/opencode/database.rs`)

- **message** table (required columns):
  - `id` (primary key)
  - `session_id` (joins to session)
  - `data` (JSON blob)
  - `time_created` (optional, integer timestamp milliseconds)

- **part** table (optional):
  - `message_id` (foreign key to message)
  - `data` (JSON blob with step metadata)
  - `time_created` (optional)

- **session** table (optional):
  - `id` (primary key)

**SQL Query Pattern:** (lines 69-76, 202, 265)

```sql
SELECT m.id, m.session_id, {time}, m.data FROM message m{join}{filter}
WHERE ({cutoff_check})
  AND json_valid(m.data)
  AND json_extract(m.data,'$.role') = 'assistant'
  AND json_extract(m.data, '$.providerID') IN ('opencode-go', 'opencode')
  
SELECT p.message_id, p.data FROM part p
WHERE p.message_id = m.id
```

**Fields Extracted from Message.data JSON:**
- `$.role` — must be "assistant"
- `$.providerID` / `$.providerId` / `$.provider_id` / `$.model.providerID` — COALESCE all variants
- `$.cost` or `$.costUSD` — numeric cost value (null = estimated from pricing model)
- `$.model` — model name for pricing lookup

**Fields Extracted from Part.data JSON (if present):**
- `$.type` — check for "step-finish" or "step_finish"
- `$.cost` or `$.costUSD` — part-level cost override

**Quotas Derived:**
- **NOT directly stored as quotas in database**
- Instead: total usage in tokens and estimated cost computed from messages; compared against separate quota data or pricing models
- Usage aggregated by time period: today, yesterday, last 30 days, daily breakdown

**Usage Computation:**
- Scans message/part data for token counts and costs
- Groups by date for daily breakdown
- Estimates cost using PricingStore if cost field is missing
- Detects unknown models for separate tracking

**Cutoff Behavior:** (line 303)
- Respects configurable timestamp cutoff to avoid re-scanning entire history
- Uses message `time_created` or session `time_created` for filtering

**Code References:**
- Database reader: `/Users/ajeesh/ws/OpenQuota/src-tauri/src/providers/opencode/database.rs:37-55` (read_database)
- Record parser: `/Users/ajeesh/ws/OpenQuota/src-tauri/src/providers/opencode/record.rs` (usage record structure)
- Scanner: `/Users/ajeesh/ws/OpenQuota/src-tauri/src/providers/opencode/scanner.rs` (usage aggregation)
- Module logic: `/Users/ajeesh/ws/OpenQuota/src-tauri/src/providers/opencode/mod.rs:161-212` (refresh_snapshot)

### 3C. Codex (ChatGPT / OpenAI)

**Source:** HTTP APIs (OAuth tokens + ChatGPT account)

**Endpoints:**
1. Usage: `https://chatgpt.com/backend-api/wham/usage`
   - Method: GET
   - Auth: Bearer token + optional ChatGPT-Account-Id header

2. Reset Credits: `https://chatgpt.com/backend-api/wham/rate-limit-reset-credits`
   - Method: GET
   - Auth: Bearer token + optional ChatGPT-Account-Id header

3. Consume Reset Credit: `https://chatgpt.com/backend-api/wham/rate-limit-reset-credits/consume`
   - Method: POST
   - Auth: Bearer token + optional ChatGPT-Account-Id header
   - Body: `{"credit_id": "...", "redeem_request_id": "..."}`

**Response Fields Used:** (from `/Users/ajeesh/ws/OpenQuota/src-tauri/src/providers/codex/mapper.rs:25-95`)

From usage endpoint:
- `rate_limit.primary_window.limit_percent` → Session quota %
- `rate_limit.primary_window.reset_time` → Session reset timestamp
- `rate_limit.secondary_window.limit_percent` → Weekly quota %
- `rate_limit.secondary_window.reset_time` → Weekly reset timestamp
- Headers:
  - `x-codex-primary-used-percent` → Fallback session percent (from header if JSON missing)
  - `x-codex-secondary-used-percent` → Fallback weekly percent (from header if JSON missing)
- `additional_rate_limits[]` → Spark model limits (filtered by name containing "spark")
- `plan_type` → Plan tier string (e.g., "plus", "pro")
- `credits_remaining` → Balance in cents (converted to USD)

From reset-credits endpoint:
- `credits[]` → Array of available reset credits with:
  - `credit_id`
  - `expires_at` (ISO timestamp)
  - Amount/status

**Percent Computation:**
- From `limit_percent` field (0–100 scale)
- From HTTP headers if JSON field missing
- Clamped to 0–100

**Quota Windows:**
1. Session (id: "session", label: "Session", period: 18000s / 5 hours)
2. Weekly (id: "weekly", label: "Weekly", period: 604800s / 7 days)
3. Spark Session (id: "spark", label: "Spark", period: 18000s) — if additional_rate_limits contains spark
4. Spark Weekly (id: "sparkWeekly", label: "Spark Weekly", period: 604800s)

**Reset Timestamp Parsing:**
- RFC3339 format or ISO
- Falls back to computing duration from rate_limit window data

**Multiple Account Support:**
- `ChatGPT-Account-Id` header optional in all requests
- Single API key can manage multiple accounts
- OpenQuota stores one credential per account variant (id or `id@account-id`)

**Code References:**
- Client: `/Users/ajeesh/ws/OpenQuota/src-tauri/src/providers/codex/client.rs:50-87` (fetch_usage, fetch_reset_credits, consume_reset_credit)
- Mapper: `/Users/ajeesh/ws/OpenQuota/src-tauri/src/providers/codex/mapper.rs:25-95` (map_usage)
- Accounts: `/Users/ajeesh/ws/OpenQuota/src-tauri/src/providers/codex/accounts.rs` (multi-account handling)

---

## 4. Refresh Cadence and Caching

**Global Refresh Interval:** (from `/Users/ajeesh/ws/OpenQuota/src-tauri/src/policy.rs`)
- All providers refresh every 5 minutes (300 seconds)
- Defined as REFRESH_INTERVAL in policy

**Failure Retry:**
- Failed requests retry after 60 seconds (FAILURE_RETRY_BACKOFF)
- Shorter window than full 5-minute cycle

**Staleness Definition:**
- Data marked "stale" if not refreshed within 10 minutes (STALE_AFTER)
- Affects UI state display (ProviderViewState.stale field)

**Per-Provider Caching:**
- Each provider response cached in memory (ProviderSnapshot)
- Source indicator: 'none' | 'cache' | 'live'
- `refreshedAt` timestamp stored with snapshot

**Rate Limit Respects:**
- Claude: Reads `retry-after` header, stores until time expires
- OpenCode: No explicit rate limit headers observed
- Codex: No explicit rate limit headers observed
- All providers respect global 5-minute minimum via REFRESH_INTERVAL

**No Polling Frequency Restrictions:**
- No "do not poll more than X times per hour" notes found in code
- Global 5-minute interval is self-imposed by OpenQuota, not enforced by APIs
- Manual refresh can be triggered more frequently (UI has refresh buttons)

---

## 5. Rate-Limit and Polling Restrictions

**Claude:**
- Reads `retry-after` response header (seconds or RFC2822 date)
- Stored in `rate_limited_until` Mutex
- Prevents immediate re-requests but doesn't override 5-minute schedule
- No explicit rate-limit quota per hour mentioned in code

**OpenCode Go:**
- Status field in response indicates `"rate-limited"` but not acted upon by client
- No explicit retry-after or rate-limit header parsing
- Follows global 5-minute refresh cycle

**Codex:**
- No rate-limit header parsing observed
- OAuth token refresh on failure (`refresh_token`, handles 429 rate limit errors)
- Follows global 5-minute refresh cycle

**General Policy:**
- None of the providers enforce "maximum N refreshes per hour"
- All defer to OpenQuota's 5-minute global interval
- Manual refresh via UI can override, subject only to HTTP timeouts (15 seconds)

---

## 6. UI Display Per Quota

**QuotaMetric Component:** (from `/Users/ajeesh/ws/OpenQuota/src/lib/QuotaMetric.svelte`)

Each quota window displays:

1. **Label** (required)
   - From QuotaWindow.label (e.g., "Session", "Weekly", "Fable")

2. **Primary Percentage Reading** (required)
   - Display toggleable: "used %" or "left %"
   - From QuotaWindow.usedPercent
   - Clamped 0–100, rounded to integer

3. **Secondary Detailed Reading** (format-dependent)
   - **Percent format:** Display % value, toggle to opposite (used ↔ left)
   - **Count format:** "N requests used" or "N requests left"
     - Computed from usedValue and limitValue
     - Unit from QuotaWindow.unit (default: "requests")
   - **Dollars format:** "$X spent" or "$X left"
     - Computed from usedValue and limitValue
     - Fixed to 2 decimal places

4. **Reset Information** (optional, if resetsAt is set)
   - Toggleable display: countdown "HH:MM" or exact time "Monday 2:30 PM"
   - Format controlled by AppSettings.resetDisplay ('countdown' | 'exact')
   - Time format controlled by AppSettings.timeFormat ('system' | 'twelveHour' | 'twentyFourHour')

5. **Pacing Indicator** (optional)
   - Shows if pace severity is 'close', 'runningOut', or 'spent'
   - Also shown if alwaysShowPacing setting is enabled
   - Displays: "~N% spare" or "runs out at HH:MM"

6. **Estimated Badge** (optional, if estimated=true)
   - Small icon indicator
   - Tooltip: "Estimated from local usage data and may differ from billed usage."
   - Or custom sourceNote if QuotaWindow.sourceNote is set

7. **Visual Progress Bar**
   - Filled to usedPercent (or remaining % if display mode is 'left')
   - Color severity: normal (green) | warning (orange) | critical (red)
   - Inline pacing tick mark at even-pace percent if available

**State Fields per ProviderViewState:**
- `snapshot` — ProviderSnapshot or null (null if not yet fetched)
- `source` — 'none' | 'cache' | 'live' (indicates freshness)
- `refreshing` — boolean (shows loading state)
- `stale` — boolean (data older than 10 minutes)
- `error` — string | null (error message if fetch failed)
- `errorKind` — ProviderErrorKind (typed error category)
- `lastAttemptAt` — timestamp of last fetch attempt

**Components Involved:**
- MetricRenderer: Maps metric definition to display component
- QuotaMetric: Renders quota windows
- UsageMetric: Renders usage history charts
- ValueMetric: Renders unbounded value displays (e.g., extra credits spent)
- StatusMetric: Renders text status (e.g., plan tier)

---

## Summary Table: Data Sources by Provider

| Provider | Quota Source | Auth | Format | Fields | Separate Weekly? | Fallback |
|----------|--------------|------|--------|--------|------------------|----------|
| Claude | HTTP API | Bearer Token (OAuth) | JSON percent | five_hour, seven_day, model-scoped | Yes (sonnet, fable) | None |
| OpenCode Go | HTTP API | Bearer Token (API Key) | JSON percent | rolling, weekly, monthly | Yes | Local DB |
| OpenCode Local | SQLite DB | File path | JSON blobs | message.data costUSD, tokens | No (computed) | None (local only) |
| Codex | HTTP API | Bearer Token + Account ID | JSON + headers | rate_limit, additional_rate_limits | Yes (spark) | None |

---

## 7. Snapshot Persistence to Disk

**YES: OpenQuota persists snapshots to disk in SQLite.**

**Database Location (macOS):**
- Path: `~/Library/Application Support/OpenQuota/openquota.db`
- Created automatically on first use
- WAL mode enabled (Write-Ahead Logging)

**Database Schema:**

Table: `provider_snapshots`
```
CREATE TABLE provider_snapshots (
  provider_id TEXT PRIMARY KEY,
  payload TEXT NOT NULL,           — Full ProviderSnapshot as JSON
  refreshed_at TEXT NOT NULL,      — RFC3339 timestamp
  identity_key TEXT                — Optional account identity for multi-account providers
);
```

Table: `daily_usage` (usage history)
```
CREATE TABLE daily_usage (
  provider_id TEXT NOT NULL,
  date TEXT NOT NULL,               — ISO date YYYY-MM-DD
  tokens INTEGER NOT NULL,
  estimated_cost_usd REAL,
  estimate_complete INTEGER NOT NULL,
  PRIMARY KEY(provider_id, date)
);
```

Also tables: `app_settings`, `panel_state`, `log_file_cache`, `provider_environment`, `provider_account_records`

**Persisted Snapshot Fields:**
- `provider_id` — provider identifier (e.g., "claude", "codex", "opencode")
- `quotas[]` — all QuotaWindow objects with percent, resets_at, format, etc.
- `value_metrics[]` — unbounded metrics (e.g., extra credits)
- `status_metrics[]` — text status displays
- `usage.today`, `usage.yesterday`, `usage.last30Days` — UsagePeriod with tokens and cost
- `usage.daily[]` — daily breakdown
- `plan` — plan tier string
- `notices[]` — warning/info messages
- `refreshed_at` — timestamp when snapshot was cached
- `warnings[]` — provider-specific warnings

**Write Frequency:**
- After every successful refresh (every 5 minutes minimum, or manual refresh)
- On failure: snapshot NOT written; cached version remains until next successful refresh
- Snapshot written inside transaction with daily_usage updates: atomic operation

**Reading Cached Snapshots:**
- Load on startup (bootstrap state)
- On refresh failure: UI displays previous cached snapshot with `source: 'cache'` and `stale: true`
- Another process can read latest quota numbers via SQLite queries to `provider_snapshots` table

**Code References:**
- Storage layer: `/Users/ajeesh/ws/OpenQuota/src-tauri/src/storage.rs:40-196` (save_snapshot_for_identity, load_snapshot_for_identity)
- Service persistence: `/Users/ajeesh/ws/OpenQuota/src-tauri/src/service.rs:457-471` (save_snapshot_for_identity call after refresh)
- Schema: `/Users/ajeesh/ws/OpenQuota/src-tauri/src/storage.rs:45-90` (CREATE TABLE statements)

---

## 8. OAuth Token Sources at Runtime

### Claude

**Sources (checked in order):**

1. **macOS Keychain (primary)**
   - Service name: `"Claude Code-credentials"` (or variant with `-next`, `-test` suffix if using other channels)
   - Account: Current system user name (or empty string as fallback)
   - Reads: `access_token` field from stored JSON
   - Location: `/Users/ajeesh/ws/OpenQuota/src-tauri/src/providers/claude/auth.rs:347-355` (keychain_candidates function)

2. **Credentials File (fallback)**
   - Path: `~/.claude/claude_ai_oauth.json`
   - Format: JSON with `claude_ai_oauth.access_token` field
   - Or custom CLAUDE_CONFIG_DIR env var
   - Scoped Keychain service if CLAUDE_CONFIG_DIR set: `"Claude Code-credentials-{hash}"` where hash is SHA256 of config dir path

3. **Environment Variable (last resort)**
   - `CLAUDE_API_KEY` env var
   - Only used if file/keychain methods fail
   - Location: `/Users/ajeesh/ws/OpenQuota/src-tauri/src/providers/claude/auth.rs:395`

**OpenQuota stores:**
- Reads tokens into memory from above sources on every refresh
- Does NOT copy tokens into OpenQuota's own database (security: avoids credential duplication)
- Reads directly from Keychain/file every time `refresh_usage()` is called

**Code references:**
- Token loading: `/Users/ajeesh/ws/OpenQuota/src-tauri/src/providers/claude/auth.rs:338-400`
- Keychain service name: `/Users/ajeesh/ws/OpenQuota/src-tauri/src/providers/claude/auth.rs:503-540`

### Codex

**Sources (checked in order):**

1. **macOS Keychain (primary)**
   - Service name: `"Codex Auth"`
   - Account: Empty string (no account discrimination)
   - Reads: JSON blob with `/tokens/access_token` field
   - Location: `/Users/ajeesh/ws/OpenQuota/src-tauri/src/providers/codex/auth.rs:208-222`

2. **Credentials Files (fallback)**
   - Standard paths (in order):
     - Custom `CODEX_HOME/auth.json` (if CODEX_HOME env var set)
     - `~/.codex/auth.json` (macOS/Linux)
     - `~/AppData/Local/Codex/auth.json` (Windows)
   - Format: JSON with `/tokens/access_token` field
   - Location: `/Users/ajeesh/ws/OpenQuota/src-tauri/src/providers/codex/auth.rs:273-302`

**OpenQuota stores:**
- Does NOT copy tokens into OpenQuota's database
- Reads from Keychain/file on every refresh
- Stores in memory only during refresh cycle

**Code references:**
- Token loading: `/Users/ajeesh/ws/OpenQuota/src-tauri/src/providers/codex/auth.rs:36-120`
- Keychain: `/Users/ajeesh/ws/OpenQuota/src-tauri/src/providers/codex/auth.rs:208-261`
- File paths: `/Users/ajeesh/ws/OpenQuota/src-tauri/src/providers/codex/auth.rs:273-302`

### OpenCode Go

**Source (answered in section 3A):**
- File: `~/.local/share/opencode/auth.json`
- Field: `/opencode-go/key`
- No Keychain; credentials never copied into OpenQuota database

---

## 9. "opencode2" Database Reference

**What it is:** The local OpenCode database (`opencode.db` and/or `opencode-next.db`) used as a secondary data source for discovering OpenAI/ChatGPT accounts.

**Context:** Codex provider (ChatGPT.com backend) can discover OpenAI accounts from two sources:
1. **Own** — Direct Codex OAuth login (Codex's own login.json or Keychain)
2. **OpenCode2** — OpenCode local database with cached OpenAI account credentials

**Database Files:**
- `~/.local/share/opencode/opencode.db` — Standard channel
- `~/.local/share/opencode/opencode-next.db` — Next/beta channel
- Or custom OPENCODE_DATA_DIR path

**How Codex uses it:**
- During account discovery, scans OpenCode's `opencode.db`/`opencode-next.db` via `opencode_credentials::reload_account()` crate
- Extracts `chatgpt_account_id` from each discovered account
- Normalizes to identity key: `opencode2_identity_key(&account.chatgpt_account_id)` → content-addressed ID (from `/Users/ajeesh/ws/OpenQuota/src-tauri/src/providers/codex/accounts.rs:340`)
- Allocates unique Codex account IDs with suffix: `codex@{hash}` for each OpenCode2 discovered account
- Displays as separate accounts in OpenQuota if logged in via OpenCode locally
- Never refreshes OpenCode2 tokens (read-only from local DB)

**Schema:** (Same as OpenCode's message/part tables; see section 3B)
- Table: `message` with JSON data blobs
- Table: `part` (optional) with step metadata

**UI Representation:**
- Shows as `"codex@{account_id_hash}"` in OpenQuota provider list
- Separate entry if different from Codex Own login
- Cannot be refreshed by OpenQuota; credentials are read-only snapshots
- Notice: "opencode2 accounts unavailable: database unreadable" if DB inaccessible

**Code references:**
- Discovery: `/Users/ajeesh/ws/OpenQuota/src-tauri/src/providers/codex/accounts.rs:340-380` (discover_opencode2_candidates, opencode2_identity_key)
- Account reconciliation: `/Users/ajeesh/ws/OpenQuota/src-tauri/src/providers/codex/accounts.rs:500-570` (reconcile_opencode2_accounts)
- Refresh guard: `/Users/ajeesh/ws/OpenQuota/src-tauri/src/providers/codex/mod.rs:295-320` (refresh_opencode2_candidate, assert_opencode2_refresh_is_never_permitted)
- Multi-db scan: `/Users/ajeesh/ws/OpenQuota/src-tauri/src/providers/opencode/paths.rs:75-115` (database_files, database discovery)
- Credential source types: `/Users/ajeesh/ws/OpenQuota/src-tauri/src/providers/codex/accounts.rs:27-45` (CodexCredentialSource::Own vs OpenCode2)

