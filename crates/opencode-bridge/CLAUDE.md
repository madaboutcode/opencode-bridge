# opencode-bridge

MCP stdio server (`src/main.rs`): gives Claude Code tools to drive opencode2
over HTTP + SSE. Full functional spec: `SPEC.md` (repo root).

## Commands

- Build this crate: `cargo build -p opencode-bridge`
- Smoke test (no client needed): pipe `initialize` + `tools/list` JSON lines into stdin — see `README.md` "Quick start".
- Live test needs `opencode2 service start`; free model `opencode-go/ox-alpha-free` (default key 402s).
- Version/help: `opencode-bridge --version` / `--help` (handled before discovery).

## Conventions

- Module layout: `main.rs` (startup/discovery) → `opencode.rs` (all wire-format knowledge) → `sse.rs` (global consumer, demux by sessionID) → `tools.rs`/`mcp.rs` (handlers/framing) → `notify.rs` (AF_UNIX callback) → `registry.rs`/`state.rs` (shared `Mutex<HashMap>` + `Arc<AppState>`).
- `error.rs`: single `Result<T>` alias over `Box<dyn Error+Send+Sync>`.
- `log.rs` macros (`lerror!`/`linfo!`/`lwarn!`) — always stderr, never stdout.
- One writer task/channel funnels all stdout replies (no interleaving).
- Callers never parse opencode responses — `opencode.rs` owns the wire format.

## Design & Documentation

- `SPEC.md` §3/§7/§8 are the contracts (robustness, correlation, accepted limitations) — read before changing dispatch, notify, or SSE paths.
- Registration-before-prompt ordering (register between `POST /session` and `POST /prompt`) is load-bearing; don't reorder.
- The notify claim is RAII (release-on-drop, explicit commit on success) — see `SPEC.md` §7.

## Testing

- Unit tests must cover: tool-surface names, `parse_model`, `matches_query`/BM25 scoring, `slugify`, `latest_assistant_text` (text vs reasoning), `Status::from_outcome`, claim idempotency, followup re-arm.
- End-to-end callback proof (async task → message arrives in session) is the test that matters; "tools/list works" is not proof.

## Constraints

- Don't add disk state — registry is in-memory by design (`SPEC.md` §3).
- `CLAUDE_CODE_MESSAGING_SOCKET` empty ⇒ callbacks disabled, degrade gracefully.
- Notify payload capped (~3KB) with pointer to `opencode_sessions` for full output.
- On connect-refused/401: re-run `opencode2 pair` once and retry (credential rot).

## Verification

- `cargo test -p opencode-bridge && cargo clippy -p opencode-bridge --all-targets -- -D warnings && cargo fmt --check`
- Manual stdio handshake + live `opencode_task(wait=true)` per `SPEC.md` §6.
