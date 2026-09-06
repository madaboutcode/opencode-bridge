# OpenCode Integration Labels Investigation

## Step 1: opencode2 auth commands

### `opencode2 auth list`
```
Deep Infra   default                     stored
Google       default                     stored
OpenAI       littleluck                  stored
OpenAI       biztier                     stored
OpenCode Go  default                     stored
Together AI  Together AI                 stored
xAI          default                     stored
```

### `opencode2 auth --help`
```
DESCRIPTION
  manage AI providers and credentials

USAGE
  opencode2 auth <subcommand> [flags]

SUBCOMMANDS
  list      list providers and credentials
  login     log in to a provider
  logout    log out from a configured provider
```

## Step 2: SQLite Database Analysis

### Databases Found
- /Users/ajeesh/.local/share/opencode/opencode.db (main database, 823MB)
- /Users/ajeesh/.local/share/opencode/opencode-dev.db
- /Users/ajeesh/.local/share/opencode/opencode-feature-ajeesh.db
- /Users/ajeesh/.local/share/opencode/opencode-fix-invalid-assistant-message.db
- /Users/ajeesh/.local/share/opencode/opencode-local.db
- /Users/ajeesh/.local/share/opencode/opencode-localdev.db

### Relevant Tables
Listed tables from opencode.db:
```
__drizzle_migrations  instruction_state     session_inbox
account               kv                    session_message
account_state         message               session_pending
control_account       migration             session_share
credential            part                  session_v2
event                 permission            todo
event_sequence        project               workspace
instruction_blob      project_directory     worktree
instruction_entry     session
```

### Schema and Data

#### `credential` table (CONTAINS LABELS)
**Schema:**
```sql
CREATE TABLE `credential` (
  `id` text PRIMARY KEY,
  `integration_id` text,
  `label` text NOT NULL,
  `value` text NOT NULL,
  `connector_id` text,
  `method_id` text,
  `active` integer,
  `time_created` integer NOT NULL,
  `time_updated` integer NOT NULL
);
```

**Data Sample:**
```
id                                    | integration_id | label
cred_016a7067f004HLluMj3yW1S7dP     | openai         | littleluck
cred_016a7067f006qd772k1HTKsVRi     | deepinfra      | default
cred_016a7067f00baDkW5o7UqH4PZx     | xai            | default
cred_05e73447b001YjhT4RaMyDgGp7     | openai         | biztier
cred_06db785eb001o5b4f3s7VXyg1T     | togetherai     | Together AI
```

#### `account` table
**Schema:**
```sql
CREATE TABLE `account` (
	`id` text PRIMARY KEY,
	`email` text NOT NULL,
	`url` text NOT NULL,
	`access_token` text NOT NULL,
	`refresh_token` text NOT NULL,
	`token_expiry` integer,
	`time_created` integer NOT NULL,
	`time_updated` integer NOT NULL
);
```
(Contains access/refresh tokens for user accounts, not integration labels)

#### `control_account` table
**Schema:**
```sql
CREATE TABLE `control_account` (
	`email` text NOT NULL,
	`url` text NOT NULL,
	`access_token` text NOT NULL,
	`refresh_token` text NOT NULL,
	`token_expiry` integer,
	`active` integer NOT NULL,
	`time_created` integer NOT NULL,
	`time_updated` integer NOT NULL,
	CONSTRAINT `control_account_pk` PRIMARY KEY(`email`, `url`)
);
```
(Contains control plane account tokens, not integration labels)

## Step 3: Storage Directory Search

### Directory Structure
```
~/.local/share/opencode/storage/
├── message/ (6 items)
├── migration (1 byte)
├── part/ (87 items)
├── project/ (5 items)
├── session/ (5 items)
└── session_diff/ (3338 items)
```

### JSON Files Containing "integration"
Found references to "integration" in session_diff JSON files, but these are session diffs, not config storage for integration labels.

## Step 4: Config Files

### Files Found
- /Users/ajeesh/.config/opencode/config.json
- /Users/ajeesh/.config/opencode/service.json
- /Users/ajeesh/.config/opencode/cli.json
- /Users/ajeesh/.config/opencode/tui.json
- /Users/ajeesh/.config/opencode/opencode.jsonc
- /Users/ajeesh/.opencode/package.json

### Content Analysis

**~/.config/opencode/config.json** contains provider configurations (NanoGPT, Google, Fireworks) with API keys, but these are LLM provider configs, not integration account labels.

**~/.config/opencode/opencode.jsonc** contains CrofAI provider models config with API keys, not integration labels.

Neither config file contains stored integration labels or account names like "littleluck" or "biztier".

## Step 5: API Endpoints

### opencode2 api command
Help text shows it accepts:
- OpenAPI operation ID, or
- HTTP method + path

Attempted endpoints (/credentials, /integration, /integrations) returned HTML web UI instead of JSON API responses, indicating these are not exposed as JSON API endpoints or the server may not have a dedicated REST API for credentials.

---

## Conclusion

**Human-readable integration labels for "openai"/codex OAuth accounts are stored in:**
`~/.local/share/opencode/opencode.db` → `credential` table → `label` column

For OpenAI accounts specifically:
- "littleluck" (integration_id: openai, credential id: cred_016a7067f004HLluMj3yW1S7dP)
- "biztier" (integration_id: openai, credential id: cred_05e73447b001YjhT4RaMyDgGp7)

Query example: `SELECT label FROM credential WHERE integration_id = 'openai'`
