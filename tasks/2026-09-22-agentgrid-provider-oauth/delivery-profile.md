# Delivery Profile — agentgrid-provider-oauth

**Status** — user-approved · version: 4 · approved: 2026-09-22 by user

**Evidence boundary** — This profile is based on `tasks/2026-09-22-agentgrid-provider-oauth/sources/provider-oauth-authority.md`, `docs/anthropic-oauth-flow.md`, `docs/openai-oauth-flow.md`, and the run plan/decisions. It intentionally does not rely on source-code or diff inspection. The checked-in provider documents report live-spike validation, but release still requires fresh redacted smoke evidence.

**Release context** — A macOS-only, local CLI proof-of-login for Claude (Anthropic) and OpenAI. The supported product is login → identity proof → agentgrid-owned Keychain persistence → later load/refresh/logout. Provider API use, tiles, quota, harness adapters, and account-switching UI are not part of this delivery.

## Supported workflows

1. `agentgrid login-claude` binds a loopback listener on port `54545` at `/callback`, prints the complete ephemeral provider authorization URL to stdout, attempts to open it in the browser, completes the PKCE authorization-code exchange using Claude's JSON token protocol, calls the Claude usage endpoint for identity, and saves the credential under `agentgrid-claude`.
2. `agentgrid login-openai` binds a loopback listener on port `1455` at `/auth/callback`, prints the complete ephemeral provider authorization URL to stdout, attempts to open it in the browser, completes the PKCE authorization-code exchange using OpenAI's `application/x-www-form-urlencoded` token protocol, extracts identity from the returned `id_token`, and saves the credential under `agentgrid-openai`.
3. A user may retain multiple accounts per provider. Credentials are enumerated by provider service, loaded with validation, and proactively refreshed five minutes before access-token expiry. Refresh rotation replaces a record atomically; a failed refresh preserves the last good record and requests re-login.
4. `agentgrid logout <provider> [account]` removes one provider-scoped account. If more than one account exists and no account selector is supplied, the command must require an explicit selector.
5. Existing normal TUI, hook, JSON-startup, quota, and adapter behavior remains unchanged.
6. OAuth account management is CLI-only for this release; no TUI option or account-management screen is added.

## Provider facts and conflict resolution

The checked-in provider documents are more specific than the task prompt's common-flow example and report different facts for the two providers:

- Claude: authorization `https://claude.ai/oauth/authorize`; token `https://api.anthropic.com/v1/oauth/token`; usage identity `https://api.anthropic.com/api/oauth/usage`; client ID `9d1c250a-e61b-44d9-88ed-5944d1962f5e`; redirect `http://localhost:54545/callback`; JSON token requests; approximately 24-hour access-token lifetime.
- OpenAI: authorization `https://auth.openai.com/authorize`; token `https://auth.openai.com/oauth/token`; client ID `app_EMoamEEZ73f0CkXaXp7hrann`; redirect `http://localhost:1455/auth/callback`; form-encoded token requests; `openid profile email offline_access`; approximately 10-day access-token lifetime; identity in the response `id_token`.
- Both flows require an unpredictable PKCE S256 challenge/verifier and exact callback-state validation. Callback error fields, missing code/state, cancellation, and bounded timeout are failures, not successful logins.

**Approved resolution of the prompt/document conflict** — per `decisions.md` user material-posture approval, use the provider-specific redirect paths and request encodings above. Do not generalize Claude to `/auth/callback` or OpenAI to JSON merely because the task prompt shows one common example.

## Security and release bar

- Long-lived credentials are stored only in macOS Keychain services `agentgrid-claude` and `agentgrid-openai`, with provider separation and account-scoped records. No plaintext/file or in-memory fallback is permitted for a successful login; Keychain unavailability is an actionable hard failure.
- Account identity is provider response data: Claude usage fields (`account_id`, org and user fields), and OpenAI required `id_token` claims (`chatgpt_account_id`, email, plan, optional org fields). OpenAI claim decoding is for display and account labeling only, never authorization. Required claims plus evidence-supported issuer/audience checks are validated; signature verification is not claimed unless a stable provider key contract is supplied.
- User-approved exception: the complete ephemeral authorization URL, including its `state` and PKCE challenge query values, is intentionally printed to stdout by the two login commands. It must never enter logs, error text, snapshots, committed fixtures, or durable run evidence. Access tokens, refresh tokens, authorization codes, and PKCE verifiers must not reach stdout, stderr, logs, snapshots, panic text, fixtures, or evidence. Identity/plan/org output remains redacted to non-credential fields.
- Credential loading validates provider and non-empty account identity, applies the five-minute refresh threshold, and never replaces a good record with a failed or unusable refresh response.
- A release defect is non-deferrable when it can cross provider/account boundaries, expose a secret, accept an unvalidated callback, silently label the wrong account, or destroy usable credentials.

## Verification posture

- Commit deterministic tests for PKCE vectors, state/callback/error/timeout behavior, credential expiry and redaction, provider-specific request encoding, identity extraction, Keychain isolation, and controlled-clock near-expiry refresh. Refresh proof must cover rotation, failed-refresh preservation, and re-login behavior and is release-blocking.
- Run one throwaway live smoke for each provider using real endpoints and a disposable/dedicated account context where available. Evidence must prove the user-visible CLI login, identity result, provider-scoped Keychain record, ordinary reload, logout cleanup, and output policy without retaining a raw authorization URL or credential. Record a real refresh only opportunistically when a credential is naturally inside the five-minute refresh window.
- Never commit live credentials, real token values, raw authorization URLs, committed live-account tests, or unredacted terminal/Keychain output. Live-network variability is evidence to capture, not permission to weaken deterministic contracts.

## Deferral posture

Out of scope for this release: token-backed provider API use after the required Claude identity call, TUI account switching/management, quota or harness integration, other providers/platforms, provider discovery, and server-scale/concurrent login. Any future change to these boundaries, to OpenAI signature verification, or to the Keychain failure posture requires a concrete scenario, consequence, safe assumption, promotion trigger in `deferred.md`, and (for material security/scope changes) user approval plus a `decisions.md` entry.

## Material choices approved

1. **Protocol authority:** use provider-specific checked-in documents: Claude `:54545/callback` with JSON token requests; OpenAI `:1455/auth/callback` with form-encoded token requests.
2. **Keychain failure:** hard failure with no in-memory or file fallback.
3. **OpenAI trust boundary:** validate required `id_token` claims plus evidence-supported issuer/audience for identity labeling only; do not claim signature verification without a stable provider key contract.
4. **Claude scopes:** use the broad task-supplied scope set for this proof-of-login.
5. **Account key:** use email as the Keychain account key, per the task prompt. Collision risk is accepted for this run and must be surfaced if live/provider evidence demonstrates same-email distinct accounts.
6. **Authorization URL output:** always print the complete ephemeral authorization URL to stdout for CLI login. This intentional user-facing exception accepts redirected-output capture risk; logs, error paths, fixtures, and durable evidence still must not retain it.
7. **Refresh evidence:** controlled-clock deterministic refresh/rotation/failure tests are mandatory. Live smoke requires ordinary reload but not forced refresh; a naturally eligible real refresh may be recorded opportunistically without handling Keychain password data.

**Scoping disposition** — user-approved material posture through version 4; advisor decomposition re-review is required before architect contracts begin.

**Amendment rule** — Any change to supported workflows, provider endpoint/path/encoding, credential storage/fallback, identity trust boundary, secret-evidence rules, or non-deferrable defects requires a versioned profile amendment, user approval, and a `decisions.md` entry naming the affected tasks.
