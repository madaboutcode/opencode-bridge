# M2 Gate Report — dashboard-native-quota

## Verdict

**APPROVE M2 / CLOSE RUN** — Sol advisor review, 2026-09-07.

## Implementation

- Commit: `7f6b585 M2: wire native quota into dashboard`
- Registry: `ClaudeProvider`, `CodexProvider`, and `OpenCodeGoProvider` are
  constructed in `quota::spawn_native_poller()`.
- Startup: one discovery pass runs before the shell starts; the scheduler then
  publishes `watch::Receiver<Vec<AccountQuota>>`.
- Render path: `main.rs` passes the receiver through `shell::run`; `App` reads
  the latest snapshot each frame and passes it to `mosaic::draw`.
- Feature test: `native_quota_watch_snapshot_reaches_the_rendered_band` proves
  a watch snapshot renders an account label, percent, and session label.
- Removed: `quota/store.rs`, its tests, the old `mod_tests.rs`, and
  `examples/quota_dump.rs`, plus all old-reader exports and references.
- `rusqlite` remains intentionally because the native opencode credential
  reader reads `opencode.db` directly.
- No `renders/*.txt` files were added.

## Verification

Independently rerun in the isolated implementation workspace before landing:

- `cargo test -p dashboard` — 464 passed, 0 failed.
- `cargo check --all-targets` — passed.
- `cargo clippy --all-targets -- -D warnings` — passed.
- `cargo test --all` — passed.
- Removal searches for `ProviderQuota`, `default_db_path`, `spawn_poller`,
  `read_all`, `quota_dump`, and `DASHBOARD_OPENQUOTA_DB` under
  `crates/dashboard` — no matches.

## Runtime Smoke Check

The bounded PTY check ran against the local `opencode2` service at
`http://127.0.0.1:49374`, with `DASHBOARD_OPENQUOTA_DB` unset and removed from
the child environment:

```sh
gtimeout --signal=TERM --kill-after=3s 35s sh -c '(sleep 25; printf q) | script -q "$SMOKE_LOG" sh -c "stty rows 42 cols 150; exec env -u DASHBOARD_OPENQUOTA_DB target/debug/dashboard --icons=plain"'
```

The dashboard exited with status 0 and the native scheduler rendered these
live rows:

- `claude`: 96%, reset 2h05
- `littleluck`: 12%, reset 4h14
- `biztier`: 0%, reset 4h59
- `opencode-go`: 0%, reset approximately 4h59

This covers all three providers and both discovered OpenAI accounts.
