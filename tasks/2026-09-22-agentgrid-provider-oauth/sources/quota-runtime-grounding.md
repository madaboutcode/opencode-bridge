# Quota Runtime Source Grounding

Read-only source checkpoint for the user-approved organic OAuth refresh expansion. Evidence gathered 2026-09-22 from `crates/dashboard/` and `tasks/2026-09-06-dashboard-native-quota.design.md`; no source or validation command changed the repo.

## Current call graph

Normal TUI startup calls `quota::spawn_native_poller` (`src/main.rs:141`, `src/quota/mod.rs:28`), which constructs Claude, Codex, and OpenCode Go providers and a `Scheduler`. `Scheduler::spawn` runs one Tokio loop (`src/quota/scheduler.rs:680,722`) that serially ticks accounts, fetches due quota, and publishes `Vec<AccountQuota>` over a watch channel to `shell::App` and `mosaic::quota_band`. The `--json` path never constructs quota polling and `json_stream` excludes quota/token fields.

The scheduler already serializes work per account and is the safe organic refresh boundary. `Provider::discover` is synchronous/read-only and runs under `spawn_blocking`; it cannot perform async refresh. `Provider::fetch` is too late because the scheduler pauses near-expiry accounts before fetch. Refresh must be an injected async, provider-neutral pre-fetch port called inside the existing scheduler loop. Do not spawn independent refresh tasks.

## Existing provider behavior

- Claude quota: `GET https://api.anthropic.com/api/oauth/usage`; current credentials come read-only from Claude Code's `Claude Code-credentials` Keychain item or `.credentials.json`; one `default` account.
- OpenAI/Codex quota: `GET https://chatgpt.com/backend-api/wham/usage` with bearer plus `ChatGPT-Account-Id`; current credentials come read-only from opencode SQLite; multiple accounts keyed by `metadata.accountID`.
- OpenCode Go: static key, no expiry; unchanged and outside this OAuth run.
- No existing provider refreshes. The scheduler's `EXPIRY_MARGIN` is 15 minutes and currently pauses near-expiry accounts until an external tool supplies a changed credential.

## Approved direction from the user

- No `accounts` or `refresh` command. OAuth management commands remain login/logout.
- Normal quota polling is the shipped consumer of agentgrid-owned OAuth credentials.
- Before quota fetch, load credentials; refresh organically when expired/about to expire; validate the replacement; atomically persist a valid rotation; preserve the last good Keychain record on failure; surface re-login required.
- This supersedes the prior “no quota integration” and “no background refresh” boundaries.

## Proposed source-aligned contract

1. `spawn_native_poller` constructs/injects an OAuth-backed credential refresher while preserving its public return type and the existing `main.rs` call.
2. Scheduler invokes the refresher synchronously within its single async loop before provider fetch. `DASHBOARD_DISABLE_QUOTA` disables discovery, Keychain access, and refresh as it disables quota today.
3. If agentgrid-owned credentials exist for a provider, discover all of them. Scheduler identity uses stable provider account ID (`Claude account_id`, OpenAI chatgpt_account_id); display label uses email; Keychain account remains email.
4. If no agentgrid-owned credential exists, preserve the current external read-only credential source unchanged. Never write/delete Claude Code or opencode-owned credentials.
5. Use a 15-minute proactive refresh threshold to align with the scheduler's existing pause boundary; deterministic boundary tests cover exact threshold, concurrency serialization, valid rotation, invalid replacement, and failure preservation.
6. Refresh or authentication failure maps to existing `RowState::CredentialDead` with a safe re-login-required message; do not add provider secrets or a new JSON/TUI credential model.
7. Existing shell, mosaic, JSON DTO, session adapters, hooks, and OpenCode Go provider remain unchanged.
8. OpenAI live release gate must prove an agentgrid-issued token is accepted by `wham/usage`; this is not provable in-repo. Failure blocks OpenAI quota integration and requires profile reassessment, not silent fallback to a different credential.

## Required task recut

Add a serialized task after OAuth CLI integration and before deterministic feature verification:

- `T05b — quota credential integration`: owns `src/quota/{mod,provider,scheduler}.rs`, Claude/Codex provider credential integration files, relevant quota design/spec and module CONTRACT updates, and focused scheduler/provider tests. It must not edit `Cargo.toml`, `lib.rs`, `main.rs`, OAuth provider protocol files, shell/mosaic/json/session code, or OpenCode Go behavior.
- T05 remains the sole owner of `main.rs` and final OAuth module/Cargo join.
- T06a depends on T05b and proves the full organic load/refresh/quota path with synthetic credentials and controlled time.

## Open decisions requiring approval/calibration

- Threshold: adopt the existing quota scheduler's 15-minute boundary instead of the profile's former five-minute boundary.
- Compatibility fallback: use agentgrid credentials when present; otherwise preserve existing Claude Code/opencode read-only quota credentials.
- Identity: stable provider account ID for scheduling/API header, email for display/Keychain account.

These three choices are the source-aligned recommendation. They avoid a second scheduler, preserve current users before agentgrid OAuth login, and keep multi-account provider identity distinct from the accepted email Keychain key.
