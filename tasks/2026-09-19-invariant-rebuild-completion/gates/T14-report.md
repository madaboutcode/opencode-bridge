# T14 — gate report

**Conformance:** yes — the sweep and its divergence checker are gone as one unit; every removed item traced to its sole owner; the reactive path (reconnect/cold-start resync, selective retry, permission backstop, unknown display) and T19 v4's provenance/expiry/active-wait/R6 rollup are unchanged; the spec no longer describes a periodic sweep; nothing outside the opencode adapter and `client.md` changed. Reviewer's explicit verdict: clean on reactive/spec inventory.
**Calibration:** delivery profile version 1 (incl. the unavailable-observation amendment) · contract / Review Frame version 2 (v2 advisor frame operative; v1 superseded)
**Passes:**
- **Pass 1:** reviewer raised one finding — `MessageFetch::NotRequested` looked like ownerless sweep-omission dead scaffolding. Contested with evidence: T19 v4's contract (`contracts/T19-opencode-heartbeat-removal.md` lines 202/277/295/343) names `NotRequested` as a required typed REST-evidence outcome and *mandates* that `resync_message_fetch`/`fetch_and_commit_detail` stop emitting it as an openness proxy — so "no production producer" is T19's design, not T14's debris. Reviewer accepted the contestation (recorded below). No other finding.
- **Pass 2:** not required — pass 1 produced one contested item that the reviewer accepted once its owner was named, and clippy surfaced two genuinely-dead checker-test helpers (`unfinished_messages`, `user_only_messages`) which were removed.
**Residuals:** none.

**Challenges:** none — the v2 frame and delivery profile were not contested.
**Contested:** reviewer disposition (Pass 1): remove `MessageFetch::NotRequested` + its test cases as dead scaffolding · implementer disposition: retain, owner = T19 v4 Rule 1's REST-evidence taxonomy · rationale: T19's own contract forbids a production producer for this variant by design, and the T14 contract requires "T19 v4 provenance … unchanged"; the boundary's "anything with another owner stays, with that owner stated" governs. Reviewer accepted after the owner was named.

## Retained-fencing note (acceptance 3)

No fence or generation was removed while it had a caller. Removed only where the deleted sweep/checker was the sole owner:

- **Transitional sweep surface (owner: the reconcile sweep, whose own code notes said "retained until T14 removes the transitional sweep's mapper surface")** — `SweepToken`(+impl), `SweepSnapshot`, `SweepBaseline`; `RestObservation::Sweep`; `map_sweep`; `begin_sweep`/`begin_sweep_at`/`sweep_snapshot`; `OpenCodeRefreshFence::{sweep, sweep_snapshot, sweep_at, baselines, resolve_sweep, can_commit_sweep, can_apply_sweep_route, latest_sweep, latest_sweep_baselines, pending_sweep, last_sweep_commit, sweep_generation}`; `SessionFence::{sweep_watermark, proof_state}`; `DetailToken.sweep_watermark`; `DetailSnapshot::Known.sweep_watermark`; the `sweep_watermark` term in `can_commit_detail`. The sweep was the only writer of `sweep_watermark` (via `sweep_at`), so removing it drops a term that was already constant-0 in production and cannot weaken the detail fence's real supersession checks (`input_watermark`, `response_watermark`, `detail_generation`, `latest_detail`, `key`, `admission_generation`, `last_detail_commit`).
- **Absence fence + its re-admission proof (owner: the sweep's absence decision)** — `SessionFence::{tombstone_operation, re_admission_proof, tombstoned}`; `ReAdmissionProof`, `ReAdmissionEvidence`, `ReAdmission`, `AdmissionRequired`, `MapperOutput::{re_admissions, admissions}`; `complete_re_admission`, `OpenCodeRefreshFence::re_admit`; `admit_route`'s `re_admit` parameter; `map_detail`'s tombstoned branch; `map_sse_fragment`'s quarantined branches; `map_permission_fragment`'s tombstoned check; `resync_session`'s tombstoned check. `tombstone_operation` had exactly one writer (`map_sweep`), which T13 had already stopped calling; the permission lane's `SessionGone` tombstone goes straight to `publish_gone`/`remove_session` and never quarantines.
- **Checker-local (owner: the R4 divergence checker)** — `run_divergence_check_once`/`_to`, `run_divergence_checker`, `maintained_samples`, `classify_divergence`, `log_divergence_sample_to`, `checker_probe_turn`; `MaintainedTurn`, `MaintainedSample`, `CheckerRestObservation`, `DivergenceClass`, `CheckerCoverage`; `DIVERGENCE_CHECK_INTERVAL`; the `initial_resync_done` `watch` (sole consumer was the checker's baseline gate); the module CONTRACT's checker guarantees/expects.

**Retained, with named owner:**

- **Detail fence** (`begin_detail_refresh`, `begin_detail_refresh_at`, `detail_snapshot`, `can_commit_detail`) — owner: the SSE detail lane (`fetch_and_commit_detail`), the reconnect resync, and the failed-resync retry lane (all still call it). This is the "independently owned detail-supersession guarantee" PLAN says T14 must preserve.
- **Permission ordering seam** (`PermissionReconcileToken`, `begin_permission_reconcile_at`, `apply_permission_reconcile`, `PermissionLane`) — owner: `run_permission_reconcile_loop` and `fetch_and_commit_detail`.
- **Absence-tombstone plumbing** (`AbsenceTombstone`, `MapperOutput.tombstones`, `publish_gone`, `remove_session`) — owner: the permission lane's `PermissionReconcileFetch::SessionGone`.
- **`tracked_native_ids` / `detail_snapshot`** — owner: the permission loop, the retry lane, and the SSE detail lane.
- **`MessageFetch::NotRequested`** — owner: T19 v4 Rule 1's REST-evidence taxonomy (contested; see above).
- **Transport keepalive (`SSE_IDLE_TIMEOUT`), request timeouts, reconnect/retry backoff (`FAILED_RESYNC_RETRY_*`)** — out of scope per the contract; untouched.
- **`PERMISSION_RECONCILE_INTERVAL` + `run_permission_reconcile_loop`** — Ajeesh's one approved periodic REST reconciliation lane; explicitly not touched.

## Current-caller inventory (acceptance 1)

Each removed item above was confirmed to have the sweep/checker as its **only** caller before deletion: `begin_sweep*`/`sweep_snapshot` had no production caller (their own `#[allow(dead_code)]` notes said "retained until T14 removes the transitional sweep's mapper surface"); `RestObservation::Sweep`/`map_sweep` were reachable only through `begin_sweep*`; `tombstone_operation`/`re_admission_proof` had their only writers in `map_sweep`/`map_detail`'s tombstoned branch; `initial_resync_done`'s only reader was `run_divergence_checker`. Nothing removed was reached from `run_sse_loop`, `run_reconnect_resync`, `run_failed_resync_retry_loop`, `run_permission_reconcile_loop`, or `fetch_and_commit_detail`. The permission `SessionGone` tombstone path (`apply_permission_reconcile` → `publish_gone` → `remove_session`) was verified to be independent of the removed quarantine machinery and its regression test still passes.

## Verification

- Reactive-path suite unchanged and passing: `cargo test -p dashboard --lib opencode` — 123 passed / 0 failed (includes reconnect, cold-start resync, selective failure, unknown display, permission backstop, and the T19 clock-silence test).
- Full dashboard library suite: 795 passed / 0 failed; all workspace integration targets green.
- Criterion 6 exact gate: `make build && make test && make clippy && make fmt` — clean.
- No change outside `crates/dashboard/src/opencode/{mod,mapper,mod_tests,mapper_tests}.rs` and `docs/specs/dashboard/client.md` (confirmed by `git status`).

**Skipped:** none.
**Rejected:** none.
**Foundation:** none.
**Deferred:** none.
