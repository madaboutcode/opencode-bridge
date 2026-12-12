# /// script
# dependencies = ["requests", "pyjwt"]
# ///
"""
Spike: prove the OpenAI device-code OAuth flow works end to end and can
fetch ChatGPT usage data (quota) with the resulting access token.

Run: uv run tasks/spike-openai-oauth.py

Flow:
  1. POST /api/accounts/deviceauth/usercode  -> device_code, user_code, ...
  2. User visits verification_uri_complete and approves.
  3. Poll POST /api/accounts/deviceauth/token until a token is issued.
  4. Decode the JWT (unverified) to pull chatgpt_account_id / plan / email.
  5. GET chatgpt.com/backend-api/wham/usage with the access token.
  6. Optionally refresh the token via POST /oauth/token.

Not production code: no persistence, no retry/backoff policy beyond the
device-code spec's own interval/slow_down/expired_token semantics.
"""

import sys
import time
import webbrowser

import jwt
import requests

CLIENT_ID = "app_EMoamEEZ73f0CkXaXp7hrann"
SCOPE = "openid profile email offline_access"

AUTH_BASE = "https://auth.openai.com"
DEVICE_CODE_URL = f"{AUTH_BASE}/api/accounts/deviceauth/usercode"
DEVICE_TOKEN_URL = f"{AUTH_BASE}/api/accounts/deviceauth/token"
REFRESH_TOKEN_URL = f"{AUTH_BASE}/oauth/token"
USAGE_URL = "https://chatgpt.com/backend-api/wham/usage"

DEFAULT_POLL_INTERVAL = 5


def redact(token: str | None, show: int = 10) -> str:
    if not token:
        return "(none)"
    return f"{token[:show]}...(len={len(token)})"


def die(step: str, resp: requests.Response) -> None:
    print(f"\n[FAIL] {step}: HTTP {resp.status_code}")
    print(resp.text)
    sys.exit(1)


def request_device_code() -> dict:
    print("[1/6] Requesting device code...")
    resp = requests.post(
        DEVICE_CODE_URL,
        data={"client_id": CLIENT_ID, "scope": SCOPE},
        headers={"Accept": "application/json"},
        timeout=30,
    )
    if not resp.ok:
        die("request_device_code", resp)
    data = resp.json()
    print(f"      device_code={redact(data.get('device_code'))}")
    print(f"      user_code={data.get('user_code')}")
    print(f"      verification_uri={data.get('verification_uri')}")
    print(f"      expires_in={data.get('expires_in')}s interval={data.get('interval')}s")
    return data


def prompt_user(device: dict) -> None:
    print("\n[2/6] Approve the login")
    user_code = device.get("user_code")
    complete_uri = device.get("verification_uri_complete")
    verification_uri = device.get("verification_uri")
    print("=" * 50)
    print(f"      Code: {user_code}")
    print("=" * 50)
    if complete_uri:
        print(f"      Opening browser: {complete_uri}")
        try:
            webbrowser.open(complete_uri)
        except Exception as exc:
            print(f"      (could not open browser automatically: {exc})")
    else:
        print(f"      Visit {verification_uri} and enter the code above.")


def poll_for_token(device: dict) -> dict:
    print("\n[3/6] Polling for token...")
    device_code = device["device_code"]
    interval = device.get("interval", DEFAULT_POLL_INTERVAL)
    deadline = time.monotonic() + device.get("expires_in", 600)

    while True:
        if time.monotonic() > deadline:
            print("[FAIL] device code expired before authorization completed")
            sys.exit(1)

        for remaining in range(interval, 0, -1):
            print(f"      waiting... next poll in {remaining}s", end="\r")
            time.sleep(1)
        print(" " * 40, end="\r")

        resp = requests.post(
            DEVICE_TOKEN_URL,
            data={
                "client_id": CLIENT_ID,
                "device_code": device_code,
                "grant_type": "urn:ietf:params:oauth:grant-type:device_code",
            },
            headers={"Accept": "application/json"},
            timeout=30,
        )

        if resp.ok:
            print("      authorized.")
            return resp.json()

        try:
            error = resp.json().get("error")
        except ValueError:
            error = None

        if error == "authorization_pending":
            continue
        if error == "slow_down":
            interval += 5
            print(f"      slow_down received, interval now {interval}s")
            continue
        if error == "expired_token":
            print("[FAIL] device code expired (server-reported)")
            sys.exit(1)

        die("poll_for_token", resp)


def decode_identity(token_response: dict) -> dict:
    print("\n[4/6] Decoding identity from JWT...")
    token = token_response.get("access_token") or token_response.get("id_token")
    if not token:
        print("[FAIL] no access_token or id_token in response")
        sys.exit(1)

    claims = jwt.decode(token, options={"verify_signature": False})

    auth_claims = claims.get("https://api.openai.com/auth", {})
    profile_claims = claims.get("https://api.openai.com/profile", {})

    account_id = auth_claims.get("chatgpt_account_id")
    plan_type = auth_claims.get("chatgpt_plan_type")
    email = profile_claims.get("email")

    print(f"      account_id={account_id}")
    print(f"      plan_type={plan_type}")
    print(f"      email={email}")

    return {"account_id": account_id, "plan_type": plan_type, "email": email}


def print_token_response(token_response: dict) -> None:
    print("\n[5/6] Token response (redacted)")
    print(f"      access_token={redact(token_response.get('access_token'))}")
    print(f"      refresh_token present={'refresh_token' in token_response}")
    print(f"      expires_in={token_response.get('expires_in')}")


def fetch_usage(access_token: str, account_id: str | None) -> None:
    print("\n[6/6] Fetching usage...")
    headers = {
        "Authorization": f"Bearer {access_token}",
        "Accept": "application/json",
    }
    if account_id:
        headers["ChatGPT-Account-Id"] = account_id

    resp = requests.get(USAGE_URL, headers=headers, timeout=30)
    if not resp.ok:
        die("fetch_usage", resp)

    print("      usage response:")
    print(resp.json())


def refresh_token(refresh: str) -> None:
    print("\n[bonus] Testing token refresh...")
    resp = requests.post(
        REFRESH_TOKEN_URL,
        data={
            "grant_type": "refresh_token",
            "client_id": CLIENT_ID,
            "refresh_token": refresh,
        },
        headers={"Accept": "application/json"},
        timeout=30,
    )
    if not resp.ok:
        die("refresh_token", resp)

    refreshed = resp.json()
    print("      refresh response (redacted):")
    print(f"      access_token={redact(refreshed.get('access_token'))}")
    print(f"      refresh_token present={'refresh_token' in refreshed}")
    print(f"      expires_in={refreshed.get('expires_in')}")


def main() -> None:
    device = request_device_code()
    prompt_user(device)
    token_response = poll_for_token(device)

    identity = decode_identity(token_response)
    print_token_response(token_response)

    access_token = token_response["access_token"]
    fetch_usage(access_token, identity["account_id"])

    refresh = token_response.get("refresh_token")
    if refresh:
        refresh_token(refresh)
    else:
        print("\n[bonus] no refresh_token in response, skipping refresh test")

    print("\nDone.")


if __name__ == "__main__":
    main()
