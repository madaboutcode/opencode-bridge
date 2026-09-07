# opencode-client

Shared library: pairing/auth against opencode2, session-list/session-message
HTTP calls, raw SSE event-stream primitive. Linked by both `opencode-bridge`
and `dashboard` — no duplicated server-talking code.

## Conventions

- No TUI deps, no MCP deps — client stays dependency-light (see root `CLAUDE.md` shared conventions).
- Owns all opencode wire-format knowledge — callers don't parse opencode responses.
- SSE primitive is raw stream only; demux/reconnect policy lives in the caller (`sse.rs` in each binary).

## Design & Documentation

- If the opencode API changes, the binary specs (`SPEC.md`, `docs/specs/dashboard/client.md`) update alongside the code — wire facts live in both places.

## Testing

- Unit tests for parsing/boundary shapes; live calls need `opencode2 service start`.

## Constraints

- Don't add TUI or MCP dependencies to this crate (breaks the workspace split).
- Don't cache `pair` results across restarts — port/password rotate.

## Verification

- `cargo test -p opencode-client && cargo clippy -p opencode-client --all-targets -- -D warnings && cargo fmt --check`
