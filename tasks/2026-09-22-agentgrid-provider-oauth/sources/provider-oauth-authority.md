# Provider OAuth Authority Index

Durable architect input for the agentgrid provider OAuth conductor run. The original task prompt was supplied at `/tmp/openai-oauth-task-prompt.md` on 2026-09-22; SHA-256: `7d9f94f7d7452027db4820dcfb83b3300e1266f012848b5275f3f871f31e1d28`. The temporary file is provenance only. Contract-critical facts below and checked-in sources are authoritative.

## Shared and CLI contract

- UX is CLI-only: `agentgrid login-claude`, `agentgrid login-openai`, and `agentgrid logout <claude|openai> [account-email]`. No TUI account-management entry point.
- Authorization code flow uses unpredictable state plus PKCE S256; callback path and state must match exactly.
- Bind the provider loopback listener before constructing/publishing the authorization URL.
- User-approved output policy: every login prints the complete ephemeral authorization URL to stdout and attempts to open it in the browser. The full URL may contain state and PKCE challenge values. It is intentional live command output, but must never enter logs, errors, snapshots, committed fixtures, or durable run evidence. Access tokens, refresh tokens, authorization codes, and PKCE verifiers remain forbidden on every output channel.
- macOS Keychain services are `agentgrid-claude` and `agentgrid-openai`; account key is email; password data is the JSON credential. No file or in-memory persistence fallback.
- Non-macOS: dashboard must compile; native Keychain dependency and implementation are target-gated. OAuth commands remain recognized and fail before browser/network work with an actionable unsupported-platform error and nonzero status.
- Refresh threshold is five minutes before `issued_at + expires_in`. A failed refresh must not replace the last good stored credential.

## Claude authority

Checked-in source: `docs/anthropic-oauth-flow.md` §§1–3, 7–9.

- Authorization: `https://claude.ai/oauth/authorize`
- Token: `https://api.anthropic.com/v1/oauth/token`
- Usage identity: `https://api.anthropic.com/api/oauth/usage`
- Client ID: `9d1c250a-e61b-44d9-88ed-5944d1962f5e`
- Redirect: `http://localhost:54545/callback`
- Scopes, exactly: `org:create_api_key user:profile user:inference user:sessions:claude_code user:mcp_servers user:file_upload`
- Authorization parameters include `response_type=code`, `code_challenge_method=S256`, and Claude-specific `code=true`.
- Token exchange is JSON and includes `grant_type`, `client_id`, `code`, `redirect_uri`, `code_verifier`, and `state`.
- Refresh is JSON and includes `grant_type=refresh_token`, `client_id`, and `refresh_token`; header `anthropic-beta: oauth-2025-04-20` is required by the checked-in evidence.
- Usage identity request headers: bearer authorization, `anthropic-version: 2023-06-01`, and `User-Agent: claude-code/2.1.260 (external, cli)`.
- Required identity fields: `account_id`, `org_id`, `org_name`, `user_id`, `user_email`, `user_name`.

## OpenAI authority

Checked-in source: `docs/openai-oauth-flow.md` §§1–3, 5–7.

- Authorization: `https://auth.openai.com/authorize`
- Token: `https://auth.openai.com/oauth/token`
- Client ID: `app_EMoamEEZ73f0CkXaXp7hrann`
- Redirect: `http://localhost:1455/auth/callback`
- Scopes, exactly: `openid profile email offline_access`
- Token exchange and refresh use `application/x-www-form-urlencoded`; exchange includes `grant_type`, `code`, `redirect_uri`, `client_id`, and `code_verifier`; refresh includes `grant_type=refresh_token`, `refresh_token`, and `client_id`.
- Decode `id_token` only for identity labels, never authorization. Require `chatgpt_account_id`, `email`, and `chatgpt_plan_type`; accept optional `org_id` and `org_name`.
- The checked-in evidence shows issuer `https://auth.openai.com/` and audience equal to the client ID. Validate those values structurally for identity labeling but do not claim signature verification.

## Task-to-authority map

| Task | Authority |
|---|---|
| A00/T01 | This file shared contract; delivery profile security/verification; PLAN data contracts |
| T02 | This file Keychain/non-macOS contract; delivery profile storage posture; decisions on hard failure/account key |
| T03 | `docs/anthropic-oauth-flow.md` §§1–3, 7–9; Claude facts above |
| T04 | `docs/openai-oauth-flow.md` §§1–3, 5–7; OpenAI facts above |
| T05 | CLI contract above; delivery profile supported workflows; PLAN orchestration |
| T06a | Delivery profile verification posture; PLAN testing strategy |
| T06b | Delivery profile verification posture and no-secret rules; PLAN live-evidence protocol |
| T07 | Project `CLAUDE.md` verification commands; PLAN acceptance criteria |
