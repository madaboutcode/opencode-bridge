# /// script
# dependencies = ["requests"]
# ///
"""Spike: prove the Anthropic PKCE OAuth flow works end-to-end.

Runs the full loop a Claude Code-style client uses: PKCE pair -> browser
authorize -> local callback -> code exchange -> usage fetch -> refresh.
Every request is raw HTTP (requests) against the documented Claude Code
OAuth endpoints - no SDK, this is a throwaway spike.

Run with: uv run tasks/spike-anthropic-oauth.py
"""

import base64
import hashlib
import http.server
import json
import secrets
import sys
import time
import urllib.parse
import uuid
import webbrowser

import requests

CLIENT_ID = "9d1c250a-e61b-44d9-88ed-5944d1962f5e"
REDIRECT_HOST = "127.0.0.1"
REDIRECT_PORT = 54545
REDIRECT_URI = f"http://localhost:{REDIRECT_PORT}/callback"
AUTHORIZE_URL = "https://claude.ai/oauth/authorize"
TOKEN_URL = "https://api.anthropic.com/v1/oauth/token"
USAGE_URL = "https://api.anthropic.com/api/oauth/usage"
SCOPE = "org:create_api_key user:profile user:inference user:sessions:claude_code user:mcp_servers user:file_upload"
USER_AGENT = "claude-code/2.1.260 (external, cli)"
CALLBACK_TIMEOUT_SECONDS = 120

CLOSE_TAB_HTML = """<!doctype html>
<html><head><title>Anthropic OAuth spike</title></head>
<body style="font-family: sans-serif; text-align: center; margin-top: 4em;">
<h2>Authorization received</h2>
<p>You can close this tab and return to the terminal.</p>
</body></html>"""

ERROR_HTML = """<!doctype html>
<html><head><title>Anthropic OAuth spike</title></head>
<body style="font-family: sans-serif; text-align: center; margin-top: 4em;">
<h2>Authorization failed</h2>
<p>{message}</p>
<p>You can close this tab and return to the terminal.</p>
</body></html>"""


def generate_pkce_pair() -> tuple[str, str]:
    verifier = base64.urlsafe_b64encode(secrets.token_bytes(32)).decode("ascii").rstrip("=")
    digest = hashlib.sha256(verifier.encode("ascii")).digest()
    challenge = base64.urlsafe_b64encode(digest).decode("ascii").rstrip("=")
    return verifier, challenge


class CallbackHandler(http.server.BaseHTTPRequestHandler):
    def do_GET(self) -> None:  # noqa: N802 (stdlib method name)
        parsed = urllib.parse.urlparse(self.path)
        if parsed.path != "/callback":
            self.send_response(404)
            self.end_headers()
            return

        params = urllib.parse.parse_qs(parsed.query)
        error = params.get("error", [None])[0]
        code = params.get("code", [None])[0]

        self.send_response(200)
        self.send_header("Content-Type", "text/html; charset=utf-8")
        self.end_headers()

        if error:
            description = params.get("error_description", [""])[0]
            message = f"{error}: {description}" if description else error
            self.wfile.write(ERROR_HTML.format(message=message).encode("utf-8"))
            self.server.oauth_error = message  # type: ignore[attr-defined]
        else:
            self.wfile.write(CLOSE_TAB_HTML.encode("utf-8"))
            self.server.oauth_code = code  # type: ignore[attr-defined]

    def log_message(self, fmt: str, *args) -> None:  # noqa: A002
        pass  # keep stdout/stderr clean; nothing to log for a spike


def wait_for_callback() -> str:
    server = http.server.HTTPServer((REDIRECT_HOST, REDIRECT_PORT), CallbackHandler)
    server.timeout = 1
    server.oauth_code = None  # type: ignore[attr-defined]
    server.oauth_error = None  # type: ignore[attr-defined]

    print(f"    Listening on http://{REDIRECT_HOST}:{REDIRECT_PORT}/callback")

    deadline = time.monotonic() + CALLBACK_TIMEOUT_SECONDS
    try:
        while server.oauth_code is None and server.oauth_error is None:  # type: ignore[attr-defined]
            if time.monotonic() > deadline:
                print(f"ERROR: no callback received within {CALLBACK_TIMEOUT_SECONDS}s.")
                sys.exit(1)
            server.handle_request()
    finally:
        server.server_close()

    if server.oauth_error is not None:  # type: ignore[attr-defined]
        print(f"ERROR: authorization denied or failed: {server.oauth_error}")  # type: ignore[attr-defined]
        sys.exit(1)

    return server.oauth_code  # type: ignore[attr-defined]


def redact(value: object) -> str:
    if not isinstance(value, str) or not value:
        return "<absent>"
    return f"{value[:10]}... (len={len(value)})"


def print_token_response(label: str, data: dict) -> None:
    print(f"    --- {label} ---")
    for key, value in data.items():
        if "token" in key.lower():
            print(f"    {key}: {redact(value)}")
        else:
            print(f"    {key}: {value}")


def fail_on_bad_response(step: str, response: requests.Response) -> None:
    if response.ok:
        return
    print(f"ERROR: {step} failed with HTTP {response.status_code}")
    try:
        print(json.dumps(response.json(), indent=2))
    except ValueError:
        print(response.text)
    sys.exit(1)


def exchange_code_for_token(code: str, verifier: str, state: str) -> dict:
    body = {
        "grant_type": "authorization_code",
        "client_id": CLIENT_ID,
        "code": code,
        "redirect_uri": REDIRECT_URI,
        "code_verifier": verifier,
        "state": state,
    }
    headers = {
        "Content-Type": "application/json",
        "User-Agent": USER_AGENT,
    }
    try:
        response = requests.post(TOKEN_URL, json=body, headers=headers, timeout=30)
    except requests.RequestException as exc:
        print(f"ERROR: token exchange request failed: {exc}")
        sys.exit(1)
    fail_on_bad_response("token exchange", response)
    return response.json()


def fetch_usage(access_token: str) -> dict:
    headers = {
        "Authorization": f"Bearer {access_token}",
        "anthropic-version": "2023-06-01",
        "User-Agent": USER_AGENT,
        "Content-Type": "application/json",
    }
    try:
        response = requests.get(USAGE_URL, headers=headers, timeout=30)
    except requests.RequestException as exc:
        print(f"ERROR: usage request failed: {exc}")
        sys.exit(1)
    fail_on_bad_response("usage fetch", response)
    return response.json()


def refresh_token(refresh_token_value: str) -> dict:
    body = {
        "grant_type": "refresh_token",
        "client_id": CLIENT_ID,
        "refresh_token": refresh_token_value,
    }
    headers = {
        "Content-Type": "application/json",
        "anthropic-beta": "oauth-2025-04-20",
        "User-Agent": USER_AGENT,
    }
    try:
        response = requests.post(TOKEN_URL, json=body, headers=headers, timeout=30)
    except requests.RequestException as exc:
        print(f"ERROR: token refresh request failed: {exc}")
        sys.exit(1)
    fail_on_bad_response("token refresh", response)
    return response.json()


def main() -> None:
    print("[1/6] Generating PKCE pair...")
    verifier, challenge = generate_pkce_pair()
    print(f"    code_verifier:  {redact(verifier)}")
    print(f"    code_challenge: {redact(challenge)}")

    state = str(uuid.uuid4())

    print("[2/6] Starting callback server and opening browser...")
    auth_params = {
        "response_type": "code",
        "client_id": CLIENT_ID,
        "redirect_uri": REDIRECT_URI,
        "code_challenge": challenge,
        "code_challenge_method": "S256",
        "scope": SCOPE,
        "state": state,
        "code": "true",
    }
    auth_url = f"{AUTHORIZE_URL}?{urllib.parse.urlencode(auth_params)}"
    print(f"    {auth_url}")
    opened = webbrowser.open(auth_url)
    if not opened:
        print("    Could not open a browser automatically - open the URL above manually.")

    print("[3/6] Waiting for authorization callback (timeout 120s)...")
    code = wait_for_callback()
    print(f"    Received authorization code: {redact(code)}")

    print("[4/6] Exchanging code for token...")
    token_data = exchange_code_for_token(code, verifier, state)
    print_token_response("token response", token_data)

    access_token = token_data.get("access_token")
    refresh_token_value = token_data.get("refresh_token")
    if not access_token:
        print("ERROR: no access_token in token response.")
        sys.exit(1)

    print("[5/6] Fetching usage data...")
    usage_data = fetch_usage(access_token)
    print("    --- usage response ---")
    print(json.dumps(usage_data, indent=2))

    print("[6/6] Testing token refresh...")
    if not refresh_token_value:
        print("    No refresh_token was returned - skipping refresh test.")
        return

    refreshed = refresh_token(refresh_token_value)
    print_token_response("refresh response", refreshed)

    new_access_token = refreshed.get("access_token")
    new_refresh_token = refreshed.get("refresh_token")
    if new_access_token and new_access_token != access_token:
        print("    access_token changed after refresh: yes")
    else:
        print("    access_token changed after refresh: no (unexpected)")
    print(f"    new refresh_token present: {bool(new_refresh_token)}")
    print(f"    new expires_in: {refreshed.get('expires_in')}")


if __name__ == "__main__":
    try:
        main()
    except KeyboardInterrupt:
        print("\nInterrupted.")
        sys.exit(130)
