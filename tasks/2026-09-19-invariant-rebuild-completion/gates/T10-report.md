# T10 — gate report

**Conformance:** yes — reviewer's explicit verdict: all 6 acceptance criteria PASS (finished-session detection live-verified; no false negatives, live-verified against a ~20s streaming turn plus unit tests for every inconclusive-state edge case; cost mechanism justified — the old gate was unreachable in production, the fix adds one `?limit=1` probe per session per observation and preserves the existing full-fetch cost path unchanged; both call sites (`mod.rs`, `mapper.rs`) run identical `is_running` bodies; `make build && make test && make clippy && make fmt` clean workspace-wide; no changes to epoch handling, permission-lane code, or `run_reconcile_sweep`'s structure).
**Calibration:** delivery profile version 1 · contract / Review Frame version 1 (confirmed matching before start).
**Passes:** 1 — reviewer (`ask_opus`) found zero defects on first pass; verdict "clean. Ready to gate." No pass 2 run (refine-loop: pass 1 clean → done).

## What changed

- `crates/opencode-client/src/opencode.rs`: added `Message::finish: Option<String>` (the wire signal a completed/failed assistant message carries — `"stop"` on success, live-verified); added `Client::list_latest_message` (`GET /session/{id}/message?limit=1`, sharing a new private `list_messages_query` with the existing `list_messages`); added pure fn `latest_message_finished(&[Message]) -> bool` (max-by-`time.created`, true only for a terminal assistant message); 8 new unit tests.
- `crates/opencode-client/src/lib.rs`: re-exported `latest_message_finished`.
- `crates/dashboard/src/opencode/mod.rs`: `is_running` changed from reading `SessionInfo::outcome`/`time.idle` (never populate on the live server — T08) to reading a `MessageFetch` via `latest_message_finished`, defaulting to running (`true`) when inconclusive. Both call sites (`run_reconcile_sweep`, `fetch_and_commit_detail`) now do a cheap `list_latest_message` probe first, decide via `is_running(&probe)`, and only then — unchanged from before — pay for the full `list_messages` fetch when the probe says finished.
- `crates/dashboard/src/opencode/mapper.rs`: `is_running` given the identical body, now reading the same `MessageFetch` already passed into `observation_kind` instead of `info`.
- `crates/dashboard/src/opencode/mapper_tests.rs`: updated the shared `messages()` fixture to carry a terminal `finish` (every caller pairs it with an expected finished/`ClosedNow` outcome); added 2 regression tests reproducing T08's exact server condition (`outcome`/`idle` both absent) in both directions (terminal message → `ClosedNow`; no message proof → `OpenNow`).
- `crates/opencode-bridge/src/tools.rs`: mechanical only — added the new `finish` field to existing `Message` test literals so they compile against the shared struct. `tools.rs:530`'s own separate `is_running`-equivalent logic (out of scope per contract boundary) untouched.

## Live verification (real server, not synthetic-only)

Two throwaway Rust examples under `crates/opencode-client/examples/` (deleted after use, not committed), paired against the running `opencode2` server (`beta-17823`, `http://127.0.0.1:49374`):
1. Created and prompted a session; confirmed `finish: Some("stop")` deserializes on the completed assistant message, and `?limit=1` returns byte-identical newest-message data to the full list.
2. Confirmed a never-prompted session's `?limit=1` returns zero messages → reads as running (no false "finished").
3. Prompted a deliberately slow (~500-word) request and polled `?limit=1` every 200ms for ~20s of real streaming; every sample correctly read as still-running — never misread as finished mid-turn.

**Residuals:** none.

**Challenges:** none.
**Contested:** none.
