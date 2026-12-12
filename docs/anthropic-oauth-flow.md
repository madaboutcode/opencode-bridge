# Claude (Anthropic) OAuth Flow Documentation

**Date:** 2026-09-22  
**Source:** Spike investigation + Claude Code's published OAuth reference  
**Reference:** `tasks/spike-anthropic-oauth.py`, https://code.claude.com/docs (OAuth reference)

---

## Overview

Claude Code (Anthropic) uses a standard OAuth 2.0 authorization code flow with PKCE (Proof Key for Code Exchange) for user authentication. This document describes the exact endpoints, flow structure, and credential lifecycle based on Claude Code's implementation and the spike validation.

---

## 1. Flow Structure (Three Legs)

The flow consists of three HTTP exchanges, matching OpenAI's pattern:

### Leg 1: Authorization Request
User initiates login. Client generates PKCE challenge and directs user to authorization URL.

```
GET https://claude.ai/oauth/authorize?
  response_type=code
  &client_id=9d1c250a-e61b-44d9-88ed-5944d1962f5e
  &redirect_uri=http://localhost:54545/callback
  &scope=org:create_api_key%20user:profile%20user:inference%20user:sessions:claude_code%20user:mcp_servers%20user:file_upload
  &code_challenge=<PKCE_S256_challenge>
  &code_challenge_method=S256
  &state=<random_state>
  &code=true
```

**Key parameters:**
- `client_id`: `9d1c250a-e61b-44d9-88ed-5944d1962f5e` (Claude Code's registered app)
- `redirect_uri`: `http://localhost:54545/callback` (local loopback, custom port for Claude Code)
- `scope`: Multi-scoped for API key creation, profile, inference, Claude Code sessions, MCP servers, file upload
- `code_challenge`: Base64URL-encoded SHA256 hash of the PKCE verifier
- `code_challenge_method`: `S256` (required, SHA256 method)
- `state`: CSRF protection token (must round-trip and be validated on return)
- `code=true`: Indicates this is a code-grant flow (Claude-specific parameter)

### Leg 2: Token Exchange
After user logs in and approves, Claude redirects to the callback with `code` and `state`:

```
GET http://localhost:54545/callback?
  code=<authorization_code>
  &state=<must_match_sent_state>
```

Client validates `state`, then exchanges the code for tokens:

```
POST https://api.anthropic.com/v1/oauth/token
Content-Type: application/json

{
  "grant_type": "authorization_code",
  "client_id": "9d1c250a-e61b-44d9-88ed-5944d1962f5e",
  "code": "<authorization_code>",
  "redirect_uri": "http://localhost:54545/callback",
  "code_verifier": "<PKCE_verifier>",
  "state": "<state>"
}
```

**Response:**
```json
{
  "access_token": "sk-ant-...",
  "token_type": "Bearer",
  "expires_in": 86400,
  "refresh_token": "sk-ant-refresh-...",
  "scope": "org:create_api_key user:profile user:inference user:sessions:claude_code user:mcp_servers user:file_upload"
}
```

- `access_token`: Bearer token for API calls (sk-ant-* format, valid ~24 hours)
- `refresh_token`: Long-lived refresh credential (can be used to obtain new tokens)
- `expires_in`: Access token lifetime in seconds (~24 hours = 86400 seconds)
- `scope`: Approved scopes from the authorization request
- `token_type`: Always "Bearer"

### Leg 3: Access Token Refresh (When Expired)
When access token approaches expiry, use the refresh token to get a new one:

```
POST https://api.anthropic.com/v1/oauth/token
Content-Type: application/json
anthropic-beta: oauth-2025-04-20

{
  "grant_type": "refresh_token",
  "client_id": "9d1c250a-e61b-44d9-88ed-5944d1962f5e",
  "refresh_token": "<refresh_token>"
}
```

**Response:** Same structure as leg 2 (new access + refresh tokens)

---

## 2. PKCE (Proof Key for Code Exchange)

Required for security. Mitigates authorization code interception attacks.

### Generation (Client-side)
```python
# Generate random 43-128 character string (base64url-safe)
verifier = base64.urlsafe_b64encode(secrets.token_bytes(32)).decode("ascii").rstrip("=")
# Typically 43 characters for 32 bytes of entropy

# Create SHA256 challenge
challenge = base64.urlsafe_b64encode(hashlib.sha256(verifier.encode()).digest()).decode("ascii").rstrip("=")
```

### Usage
- Send `code_challenge` in authorization request (leg 1)
- Send `code_verifier` in token exchange (leg 2)
- Anthropic validates: `sha256(code_verifier) == code_challenge`

Spike validation: `tasks/spike-anthropic-oauth.py` lines 54-58, 141-160

---

## 3. User Identity & Org Information

User identity is obtained via the `/api/oauth/usage` endpoint after authentication (separate API call, not in token response).

**Usage endpoint:**
```
GET https://api.anthropic.com/api/oauth/usage
Authorization: Bearer <access_token>
anthropic-version: 2023-06-01
User-Agent: claude-code/2.1.260 (external, cli)
```

**Response:**
```json
{
  "account_id": "...",
  "org_id": "...",
  "org_name": "...",
  "user": {
    "id": "...",
    "email": "user@example.com",
    "name": "User Name",
    "created_at": "2026-01-01T00:00:00Z",
    "role": "owner"
  },
  "usage": {
    "items": [
      {
        "type": "claude-3-5-sonnet",
        "requests": 1234,
        "input_tokens": 567890,
        "output_tokens": 123456,
        "cache_creation_input_tokens": 0,
        "cache_read_input_tokens": 0
      }
    ]
  }
}
```

**Extracted fields for persistence:**
- `account_id`: Unique account identifier
- `org_id`: Organization ID (for org-level scoping)
- `org_name`: Human-readable organization name
- `user.email`: User's email address
- `user.id`: User's unique ID within the organization

---

## 4. Credential Storage Structure

What should be persisted after successful OAuth:

```rust
struct StoredCredential {
    access_token: String,           // Bearer token (~24 hours validity)
    refresh_token: String,          // Long-lived, for future refreshes
    expires_in: u64,                // Seconds (typically 86400 = 24 hours)
    issued_at: Instant,             // When access_token was minted
    
    // Identity facts from usage endpoint
    account_id: String,
    org_id: String,
    org_name: String,
    user_email: String,
    user_id: String,
    user_name: String,
}
```

**Storage backend:** SQLite (per omp pattern) or Keychain (per agentgrid decision)  
**Key derivation:** Use email or `user_id` as the storage key

---

## 5. Loopback Callback Details

The authorization response must redirect to a local HTTP server:

```python
# Bind a temporary HTTP server on :54545/callback
server = http.server.HTTPServer(("127.0.0.1", 54545), CallbackHandler)

# Wait for redirect with authorization code
# GET http://localhost:54545/callback?code=...&state=...
```

**Handling:**
1. Extract `code` and `state` from query params
2. Validate `state` matches the one sent in leg 1
3. Extract `code` for leg 2 exchange
4. Display success page to user
5. Shut down the HTTP server

Spike implementation: `tasks/spike-anthropic-oauth.py` lines 61-112

---

## 6. API Usage (After Auth)

Example: fetch available models

```
GET https://api.anthropic.com/v1/models
Authorization: Bearer <access_token>
anthropic-version: 2023-06-01
```

**Headers:**
- `Authorization: Bearer <access_token>`
- `anthropic-version: 2023-06-01` (or later, required for Anthropic API)

If 401 returned: refresh token and retry (or prompt user to re-authenticate)

---

## 7. Error Handling

### Authorization Endpoint Errors
User denies or an error occurs at `claude.ai/oauth/authorize`:

```
GET http://localhost:54545/callback?
  error=access_denied
  &error_description=User+denied+authorization
  &state=<state>
```

**Codes:** `access_denied`, `invalid_scope`, `server_error`, etc.

### Token Exchange Errors
Invalid code, PKCE mismatch, or server error:

```
POST https://api.anthropic.com/v1/oauth/token
HTTP 400

{
  "error": "invalid_code",
  "error_description": "The authorization code is invalid or expired."
}
```

**Codes:** `invalid_code`, `invalid_grant`, `invalid_scope`, `invalid_request`, `server_error`, etc.

### Timeout & Cancellation
- Poll timeout: If user doesn't approve within ~120 seconds, stop and return error
- User cancel: If user closes browser tab or denies explicitly, authorization endpoint returns error (see above)

---

## 8. Refresh Token Rotation & Expiry

**Access token expiry:** ~24 hours (86400 seconds)  
**Refresh token lifetime:** Not specified; Claude Code docs suggest 30-day grant validity with auto-refresh  
**Proactive refresh strategy:**
- Check `issued_at + expires_in` before each API call
- Refresh if: `now >= issued_at + expires_in - 300` (refresh 5 min before expiry)
- On refresh, store new `access_token`, `refresh_token`, and `issued_at`

**Revocation:** User can revoke via Claude account settings; agentgrid receives 401 Unauthorized on subsequent API calls with revoked token

---

## 9. Scope Meanings

The scopes approved in the authorization request control what the credential can access:

| Scope | Permission |
|-------|-----------|
| `org:create_api_key` | Create API keys for programmatic access |
| `user:profile` | Read user profile information |
| `user:inference` | Make inference calls (send messages to Claude) |
| `user:sessions:claude_code` | Access Claude Code sessions and workspace context |
| `user:mcp_servers` | Manage MCP (Model Context Protocol) servers |
| `user:file_upload` | Upload files for processing |

Claude Code requests all of these for full functionality. Minimal viable scopes would be `user:profile` + `user:inference` for basic API access.

---

## 10. Spike Validation

Spike run: `tasks/spike-anthropic-oauth.py` (2026-09-22)

**Validated flow:**
- ✅ PKCE generation and S256 hashing
- ✅ Authorization URL formatting and browser redirect
- ✅ State round-trip validation
- ✅ Code exchange with token endpoint
- ✅ Token response parsing (access + refresh tokens)
- ✅ Usage endpoint call (identity extraction)
- ✅ Token refresh (new tokens on demand)
- ✅ Access token validity (~24 hours)

**Client ID used:** `9d1c250a-e61b-44d9-88ed-5944d1962f5e` (Claude Code public app, published in spike)

---

## 11. Implementation Checklist

For agentgrid Claude OAuth support:

- [ ] Generate PKCE verifier (32 bytes base64url-encoded) and S256 challenge
- [ ] Build authorization URL with `client_id`, loopback callback, state token, required scopes
- [ ] Bind HTTP server on `127.0.0.1:54545/callback` (or configurable port)
- [ ] Open authorization URL in user's browser (or display and instruct user to visit)
- [ ] Wait for redirect with `code` and `state` (timeout ~120 sec)
- [ ] Validate `state` round-trip
- [ ] Exchange `code` + `code_verifier` for tokens at `https://api.anthropic.com/v1/oauth/token`
- [ ] Fetch usage data from `https://api.anthropic.com/api/oauth/usage` to get identity
- [ ] Store credential in persistent storage (email or user_id as key)
- [ ] On subsequent launches: check storage, refresh if `expires_in` threshold breached
- [ ] Handle token refresh via `grant_type=refresh_token`
- [ ] Handle errors: invalid code, user denied, server error, timeout
- [ ] Display user-facing instructions (URL to visit, confirm authorization)

---

## 12. Comparison with OpenAI OAuth

| Aspect | Claude (Anthropic) | OpenAI |
|--------|------|-------|
| **Authorization URL** | `claude.ai/oauth/authorize` | `auth.openai.com/authorize` |
| **Token URL** | `api.anthropic.com/v1/oauth/token` | `auth.openai.com/oauth/token` |
| **Callback Port** | 54545 (configurable in spike) | 1455 (hardcoded in omp) |
| **PKCE Method** | S256 (required) | S256 (required) |
| **Access Token TTL** | ~24 hours (86400 sec) | ~10 days (864000 sec) |
| **Refresh Token** | Yes, included in response | Yes, included in response |
| **Identity Source** | Separate `/api/oauth/usage` call | JWT id_token in token response |
| **Scope Format** | Space-separated, org/user prefixed | Space-separated, generic names |
| **Token Format** | sk-ant-* (Anthropic prefix) | eyJ...* (JWT) for OpenAI, eyJ...* for id_token |

Both flows are architecturally identical (authorization code + PKCE + refresh), differing mainly in endpoint URLs, identity delivery, and token lifetimes.

