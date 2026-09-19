# M1 — Correct one-shot snapshot — milestone outcome

**Verdict:** signed off by the advisor 2026-09-18, against delivery-profile.md v1.1.

**Run branch:** `feat/agentgrid-json-state-stream`
**Gated tasks and commits:** T01 `d137880` (PASS, 2 passes), T02 `76ab7e6` (PASS, 1 pass)

**Fit review:** a fresh reviewer with no prior context on T01/T02 (`M1-milestone-reviewer`)
traced the integration seam directly against the code, not the task reports.

1. Decomposition held — T02's `sink.rs` consumes T01's `build_snapshot`/DTO types
   with no boundary drift; the envelope is built entirely inside T01's function.
2. No unjustified duplication — the private 4-line `sink::drain`/`shell::app::drain`
   duplication is justified (source in a must-not-touch module, no domain logic);
   `dto::fold_counts` vs `mosaic::compute_header_counts` is not duplication (R28
   inventory scope vs R29 layout scope are genuinely different aggregates).
3. Acceptance bar met — R1-R4, R7, R13-R15, R17-R31, R40-R43, R50 traced to
   specific code and tests. R31 exclusion verified structurally and by a
   serialized-JSON test. No live opencode2 service was available to the fit
   reviewer, so end-to-end verification was via unconditional code-path tracing
   rather than a live run; the advisor accepted this as a manual-verification-depth
   gap, not a test-coverage gap, given R7 (zero-session snapshot is valid) lets
   the existing process-level test exercise the full path without live sessions.
4. Both Foundation workarounds sound in the assembled result — T01's `pub(crate)`
   widening is used only where declared; T02's quota-poller gate structurally
   isolates `--json` from a channel it never creates, and the TUI path's
   behavior/call order is unchanged.

**Confirmed post-sign-off (advisor's one annotation):** `crates/dashboard/tests/json_stream_cli.rs`'s
two tests (`json_flag_emits_one_snapshot_line_and_exits_zero_on_sigint`,
`without_json_flag_never_emits_the_json_envelope_on_stdout`) are plain `#[test]`,
not `#[ignore]`d, and are discovered by `cargo test -p dashboard --test json_stream_cli -- --list`.
They run as part of `cargo test --all`.

**Deferred items retained, not promoted:** T01's DefaultHasher stability (LOW,
no new evidence). T02's quota-poller Keychain hang on the TUI path (promotion
trigger — a consumer needing non-interactive TUI operation — not met by M2/M3's
scope; raised with the user directly as a defect outside this run).

**Challenges/contests:** none, at task level or milestone level.
