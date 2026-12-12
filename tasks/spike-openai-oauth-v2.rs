---
[package]
edition = "2021"

[dependencies]
tokio = { version = "1", features = ["full"] }
reqwest = { version = "0.12", default-features = false, features = ["json", "rustls-tls"] }
serde = { version = "1", features = ["derive"] }
serde_json = "1"
base64 = "0.22"
sha2 = "0.10"
rand = "0.8"
url = "2"
---
//! Throwaway spike: omp's REAL OpenAI browser/PKCE OAuth flow
//! (`authorization_code` grant) — NOT the device-code flow.
//!
//! The coordinator's first request asked for the device-code flow
//! (`openai-codex-device` provider); this spike is the follow-up redirect to
//! the *other* flow omp treats as primary: `login "oauth-code"` on the
//! `openai-codex` provider, with a local loopback callback on port 1455.
//! Device-code stays a documented fallback in omp for when 1455 is
//! unavailable or the browser callback 403s — this file does not touch it.
//!
//! Source of truth (cloned at /tmp/oh-my-pi, inspected 2026-09-22):
//!   - packages/catalog/src/compat/rules/auth/openai-codex.kdl
//!       -> authorize-url, scopes, pkce #true, callback port=1455
//!          path="/auth/callback" redirect-uri="http://localhost:1455/auth/callback"
//!          port-fallback=#false, token url, refresh block
//!   - packages/ai/src/registry/oauth/openai-codex.ts
//!       -> createOpenAICodexAuthorizationUrl (same params), exchangeCodeForToken,
//!          getTokenProfile (JWT claim extraction)
//!   - packages/ai/src/registry/engine/oauth-code.ts
//!       -> DeclarativeOAuthCodeFlow: this is what actually runs the KDL rule;
//!          the .ts functions above are a parallel hand-written mirror, not dead code
//!   - packages/ai/src/registry/oauth/pkce.ts
//!       -> generatePKCE: 96 random bytes -> base64url verifier, SHA-256 -> base64url challenge
//!   - packages/ai/src/registry/oauth/callback-server.ts
//!       -> OAuthCallbackFlow: real thing is IPv4+IPv6 dual-bind, native-scheme
//!          callback, /launch redirect page, 300_000 ms timeout. This spike only
//!          reimplements the single-shot "bind :1455, read one GET, respond" core;
//!          it does NOT reproduce dual-stack binding or native-scheme handling.
//!
//! Flow:
//!   1. Generate PKCE verifier/challenge (S256) and a random `state`.
//!   2. Build the authorize URL, print it, best-effort open it in a browser.
//!   3. Bind 127.0.0.1:1455 (no fallback — OpenAI allowlists this exact
//!      redirect URI per the KDL comment) and wait for
//!      GET /auth/callback?code=...&state=...
//!   4. POST the code + verifier to https://auth.openai.com/oauth/token.
//!   5. Print access_token/refresh_token/expires_in and the JWT-derived
//!      identity (chatgpt_account_id, email, plan) the way omp's
//!      after-exchange hook (`openAICodexProfileHook`) does.
//!   6. Print the credential shape we'd persist (mirrors omp's
//!      `OAuthCredentials` type — omp stores this in SQLite, not Keychain;
//!      see prior findings).
//!
//! Run:  cargo +nightly -Zscript tasks/spike-openai-oauth-v2.rs
//! (Verified on this machine: cargo 1.93.0 / nightly toolchain installed.
//! Stable cargo does not yet support single-file scripts.)
//!
//! Not production code: no port-fallback, no IPv6 dual-bind, no native-scheme
//! callback, no retry/backoff, no token persistence, minimal error recovery.

use std::time::Duration;

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use rand::RngCore;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;
use tokio::time::timeout;

/// omp's fixed OAuth app client id (packages/ai/src/registry/oauth/openai-codex.ts:12).
const CLIENT_ID: &str = "app_EMoamEEZ73f0CkXaXp7hrann";
const AUTHORIZE_URL: &str = "https://auth.openai.com/oauth/authorize";
const TOKEN_URL: &str = "https://auth.openai.com/oauth/token";
/// Space-separated per the KDL rule's `scopes` list; joined with the default
/// scope-separator (space), matching openai-codex.ts's SCOPE constant.
const SCOPES: &str = "openid profile email offline_access api.connectors.read api.connectors.invoke";
/// OpenAI allowlists this exact URI (KDL: `port-fallback=#false`) — a busy
/// port must fail loudly, never silently fall back to a random one.
const REDIRECT_URI: &str = "http://localhost:1455/auth/callback";
const CALLBACK_PATH: &str = "/auth/callback";
const CALLBACK_PORT: u16 = 1455;
/// omp's callback-server.ts DEFAULT_TIMEOUT.
const CALLBACK_TIMEOUT: Duration = Duration::from_secs(300);

/// omp's registry/oauth/pkce.ts: 96 random bytes -> base64url verifier (no
/// padding), SHA-256 of the verifier's ASCII bytes -> base64url challenge.
fn generate_pkce() -> (String, String) {
    let mut bytes = [0u8; 96];
    rand::thread_rng().fill_bytes(&mut bytes);
    let verifier = URL_SAFE_NO_PAD.encode(bytes);
    let mut hasher = Sha256::new();
    hasher.update(verifier.as_bytes());
    let challenge = URL_SAFE_NO_PAD.encode(hasher.finalize());
    (verifier, challenge)
}

/// omp's DeclarativeOAuthCodeFlow.generateState() default case (crypto random,
/// simplified here to raw random bytes rather than its exact base64 shape —
/// only the round-trip-and-compare property matters for this spike).
fn generate_state() -> String {
    let mut bytes = [0u8; 16];
    rand::thread_rng().fill_bytes(&mut bytes);
    URL_SAFE_NO_PAD.encode(bytes)
}

/// Mirrors createOpenAICodexAuthorizationUrl (openai-codex.ts) and the KDL
/// rule's `authorize-params` block. Uses `url`'s form_urlencoded serializer so
/// spaces encode as `+`, matching JS `URLSearchParams` exactly.
fn build_authorize_url(state: &str, challenge: &str) -> String {
    let mut serializer = url::form_urlencoded::Serializer::new(String::new());
    serializer
        .append_pair("response_type", "code")
        .append_pair("client_id", CLIENT_ID)
        .append_pair("redirect_uri", REDIRECT_URI)
        .append_pair("scope", SCOPES)
        .append_pair("code_challenge", challenge)
        .append_pair("code_challenge_method", "S256")
        .append_pair("state", state)
        .append_pair("id_token_add_organizations", "true")
        .append_pair("codex_cli_simplified_flow", "true")
        .append_pair("originator", "omp-spike");
    format!("{AUTHORIZE_URL}?{}", serializer.finish())
}

/// Best-effort browser open (macOS `open`); the URL is always printed too so
/// this works headless.
fn try_open_browser(url: &str) {
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open").arg(url).spawn();
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = url; // no-op on other platforms for this spike
    }
}

struct CallbackResult {
    code: String,
    state: String,
}

/// Reimplements only the single-shot core of omp's OAuthCallbackFlow: bind
/// the exact port (no fallback), accept one connection, read the request
/// line, extract `code`/`state` from the query string, respond, and stop
/// listening. Does not reproduce omp's dual IPv4/IPv6 bind or native-scheme
/// handling.
async fn wait_for_callback(port: u16, path: &str) -> Result<CallbackResult, String> {
    let listener = TcpListener::bind(("127.0.0.1", port))
        .await
        .map_err(|e| format!("bind 127.0.0.1:{port} failed (is it already in use?): {e}"))?;
    println!("[callback] listening on http://127.0.0.1:{port}{path}");

    loop {
        let (mut socket, _) = listener
            .accept()
            .await
            .map_err(|e| format!("accept failed: {e}"))?;
        let mut reader = BufReader::new(&mut socket);
        let mut request_line = String::new();
        if reader.read_line(&mut request_line).await.unwrap_or(0) == 0 {
            continue; // client disconnected before sending anything; keep waiting
        }
        // Drain headers up to the blank line so the client doesn't see a reset.
        loop {
            let mut line = String::new();
            match reader.read_line(&mut line).await {
                Ok(0) | Err(_) => break,
                Ok(_) if line == "\r\n" || line == "\n" => break,
                Ok(_) => continue,
            }
        }

        // request_line looks like: "GET /auth/callback?code=...&state=... HTTP/1.1\r\n"
        let request_path = request_line
            .split_whitespace()
            .nth(1)
            .unwrap_or("")
            .to_string();

        if !request_path.starts_with(path) {
            respond(&mut socket, 404, "not found").await;
            continue; // e.g. a stray /favicon.ico request; keep waiting for the real callback
        }

        let parsed = url::Url::parse(&format!("http://localhost{request_path}"))
            .map_err(|e| format!("callback path did not parse as a URL: {e}"))?;
        let params: std::collections::HashMap<_, _> = parsed.query_pairs().into_owned().collect();

        if let Some(err) = params.get("error") {
            let desc = params.get("error_description").cloned().unwrap_or_default();
            respond(&mut socket, 400, "Authorization failed — you can close this tab.").await;
            return Err(format!("provider returned error={err}: {desc}"));
        }

        let (Some(code), Some(state)) = (params.get("code").cloned(), params.get("state").cloned()) else {
            respond(&mut socket, 400, "missing code/state").await;
            continue;
        };

        respond(&mut socket, 200, "Login complete — you can close this tab.").await;
        return Ok(CallbackResult { code, state });
    }
}

async fn respond(socket: &mut tokio::net::TcpStream, status: u16, body: &str) {
    let reason = if status == 200 { "OK" } else if status == 404 { "Not Found" } else { "Bad Request" };
    let response = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = socket.write_all(response.as_bytes()).await;
    let _ = socket.shutdown().await;
}

#[derive(Debug, Deserialize)]
struct TokenResponse {
    access_token: Option<String>,
    refresh_token: Option<String>,
    id_token: Option<String>,
    expires_in: Option<u64>,
    error: Option<String>,
    error_description: Option<String>,
}

/// Mirrors exchangeCodeForToken in openai-codex.ts: form-encoded POST,
/// grant_type=authorization_code, code_verifier carries the PKCE proof.
async fn exchange_code_for_token(
    client: &reqwest::Client,
    code: &str,
    verifier: &str,
) -> Result<TokenResponse, String> {
    let resp = client
        .post(TOKEN_URL)
        .form(&[
            ("grant_type", "authorization_code"),
            ("client_id", CLIENT_ID),
            ("code", code),
            ("code_verifier", verifier),
            ("redirect_uri", REDIRECT_URI),
        ])
        .timeout(Duration::from_secs(15)) // matches TOKEN_REQUEST_TIMEOUT_MS
        .send()
        .await
        .map_err(|e| format!("token request failed: {e}"))?;

    let status = resp.status();
    let body_text = resp.text().await.unwrap_or_default();
    let parsed: TokenResponse = serde_json::from_str(&body_text)
        .map_err(|e| format!("token response ({status}) did not parse as JSON: {e}\nbody: {body_text}"))?;

    if !status.is_success() || parsed.access_token.is_none() {
        let err = parsed.error.clone().unwrap_or_else(|| status.to_string());
        let desc = parsed.error_description.clone().unwrap_or_default();
        return Err(format!("token exchange failed: {err}: {desc}"));
    }
    Ok(parsed)
}

/// Decodes a JWT payload segment without signature verification — exactly
/// what omp's decodeJwt() does (it only reads claims; verification is the
/// issuer's job at request time, not the client's).
fn decode_jwt_payload(token: &str) -> Option<serde_json::Value> {
    let parts: Vec<&str> = token.split('.').collect();
    if parts.len() != 3 {
        return None;
    }
    let bytes = URL_SAFE_NO_PAD.decode(parts[1]).ok()?;
    serde_json::from_slice(&bytes).ok()
}

/// Mirrors getTokenProfile in openai-codex.ts: pulls chatgpt_account_id /
/// chatgpt_plan_type from the `https://api.openai.com/auth` claim and email
/// from `https://api.openai.com/profile`, preferring access_token but
/// falling back to id_token for either.
fn extract_identity(access_token: &str, id_token: Option<&str>) -> (Option<String>, Option<String>, Option<String>) {
    let access_claims = decode_jwt_payload(access_token);
    let id_claims = id_token.and_then(decode_jwt_payload);

    let auth_claim = |v: &serde_json::Value| v.get("https://api.openai.com/auth").cloned();
    let profile_claim = |v: &serde_json::Value| v.get("https://api.openai.com/profile").cloned();

    let account_id = access_claims
        .as_ref()
        .and_then(auth_claim)
        .and_then(|c| c.get("chatgpt_account_id").and_then(|v| v.as_str()).map(str::to_string))
        .or_else(|| {
            id_claims
                .as_ref()
                .and_then(auth_claim)
                .and_then(|c| c.get("chatgpt_account_id").and_then(|v| v.as_str()).map(str::to_string))
        });
    let plan_type = access_claims
        .as_ref()
        .and_then(auth_claim)
        .and_then(|c| c.get("chatgpt_plan_type").and_then(|v| v.as_str()).map(str::to_string))
        .or_else(|| {
            id_claims
                .as_ref()
                .and_then(auth_claim)
                .and_then(|c| c.get("chatgpt_plan_type").and_then(|v| v.as_str()).map(str::to_string))
        });
    let email = access_claims
        .as_ref()
        .and_then(profile_claim)
        .and_then(|c| c.get("email").and_then(|v| v.as_str()).map(str::to_string))
        .or_else(|| {
            id_claims
                .as_ref()
                .and_then(profile_claim)
                .and_then(|c| c.get("email").and_then(|v| v.as_str()).map(str::to_string))
        });

    (account_id, email, plan_type)
}

/// The credential shape omp actually persists (registry/oauth/types.ts
/// OAuthCredentials), stored server-side in SQLite via
/// auth/sqlite-credential-store.ts — NOT macOS Keychain. Printed here, not
/// written anywhere; this spike does no persistence.
#[derive(Debug)]
#[allow(dead_code)]
struct StoredCredential {
    access: String,
    refresh: String,
    /// epoch ms
    expires: i64,
    account_id: Option<String>,
    org_id: Option<String>,
    email: Option<String>,
    org_name: Option<String>,
    /// epoch ms of this login; refreshes preserve it.
    authorized_at: i64,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let (verifier, challenge) = generate_pkce();
    let state = generate_state();
    let auth_url = build_authorize_url(&state, &challenge);

    println!("=== omp OpenAI browser/PKCE OAuth spike ===");
    println!("Visit this URL to authorize (or it should open automatically):\n");
    println!("  {auth_url}\n");
    try_open_browser(&auth_url);

    let callback = timeout(CALLBACK_TIMEOUT, wait_for_callback(CALLBACK_PORT, CALLBACK_PATH))
        .await
        .map_err(|_| "timed out waiting for the OAuth callback (5 min)")??;

    if callback.state != state {
        return Err(format!(
            "state mismatch: sent {state}, callback returned {} — aborting, possible CSRF",
            callback.state
        )
        .into());
    }
    println!("[callback] received authorization code (state verified)");

    let client = reqwest::Client::new();
    let token = exchange_code_for_token(&client, &callback.code, &verifier).await?;
    let access_token = token.access_token.expect("checked in exchange_code_for_token");

    println!("\n=== Token response ===");
    println!("access_token:  {}...({} chars)", &access_token[..access_token.len().min(12)], access_token.len());
    if let Some(r) = &token.refresh_token {
        println!("refresh_token: {}...({} chars)", &r[..r.len().min(12)], r.len());
    }
    println!("expires_in:    {:?} seconds", token.expires_in);

    let (account_id, email, plan_type) = extract_identity(&access_token, token.id_token.as_deref());
    println!("\n=== Identity extracted from JWT claims (unverified, as omp does) ===");
    println!("chatgpt_account_id: {account_id:?}");
    println!("email:               {email:?}");
    println!("chatgpt_plan_type:   {plan_type:?}");

    if account_id.is_none() && email.is_none() {
        eprintln!("\n[WARN] omp treats this as a hard login failure (openAICodexProfileHook throws \
                    'Failed to extract account identity from token' when both are absent).");
    }

    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_millis() as i64;
    let stored = StoredCredential {
        access: access_token.clone(),
        refresh: token.refresh_token.clone().unwrap_or_default(),
        expires: now_ms + token.expires_in.unwrap_or(0) as i64 * 1000,
        account_id: account_id.clone(),
        org_id: account_id,
        email,
        org_name: plan_type,
        authorized_at: now_ms,
    };
    println!("\n=== Credential shape we'd persist (omp: SQLite, not Keychain) ===");
    println!("{stored:#?}");

    println!("\nRefresh (per KDL `refresh` block, not exercised by this spike):");
    println!("  POST {TOKEN_URL}  grant_type=refresh_token  client_id={CLIENT_ID}  refresh_token=<stored>");

    Ok(())
}
