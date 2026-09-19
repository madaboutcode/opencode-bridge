# T12 — gate report

**Conformance:** yes — the independent reviewer's explicit pass-2 verdict against
T12 contract v2 was conformant on criteria 1–6 and 8, and *incorrect* only on
criterion 7 because of a single formatting violation. That violation is not
present in the committed tree (see below), so criterion 7 passes as well. The
reviewer's per-criterion verdict, stated not inferred:

1. **yes** — `run_permission_reconcile_loop` is spawned and joined as an
   independent task (`mod.rs:231-235`, `363-415`), not inside
   `run_reconcile_sweep`.
2. **yes** — targets come from `mapper.tracked_native_ids()` (`mod.rs:381`)
   with no `list_sessions()` call, and the end-to-end loop test's fixture
   exposes no session-enumeration route, so a `list_sessions()` in the loop
   would fail the test rather than pass it.
3. **yes** — the cadence is stated and justified, not merely asserted (below).
4. **yes** — the success-path permission fetch/apply and the `Err`-path global
   `TransportFailed` fan-out are removed from `run_reconcile_sweep`; its two
   remaining roles (staleness, admission) are structurally untouched.
5. **yes** — the module `CONTRACT` (`mod.rs:21-52`) inventories all five
   coexisting mutating writers and the code supports each stated relationship.
6. **yes** — enforced ordering plus regression tests for the resync, live-SSE,
   and disjoint-baseline overlaps; independently owned detail/sweep fences stay
   attributed to their owners.
7. **fixed** — the reviewer's finding was real at the revision it reviewed and
   is resolved in the committed revision; the workspace check is clean (below).
8. **yes** — `run_sse_loop`, `run_reconnect_resync`, and `is_running` are
   untouched, and no competing generation was introduced (the permission token
   reuses `response_watermark` and `PermissionLane::generation`).

**Criterion 7 — exact result:** `make build && make test && make clippy && make fmt`
→ **exit 0**. `cargo test --all`: every one of the 13 test binaries reported
`ok` — 936 passed, 0 failed, 1 ignored (782 + 8 + 77 + 20 + 2 + 3 + 3 + 2 + 29 +
10 across ten binaries; three binaries run no tests).
`cargo clippy --all-targets -- -D warnings` clean; `cargo fmt --check` clean.

The reviewer's pass-2 finding was `mapper_tests.rs:2269-2270` — the new test
block separated from its predecessor by two consecutive blank lines, which
rustfmt's default `blank_lines_upper_bound` collapses (this repo has no
`rustfmt.toml`), failing `cargo fmt --check`. At the reviewed revision those two
lines were present; in the working tree as preserved at the provider failure
they are not — the fix landed before `coder-t12` was killed, and the replacement
implementer therefore needed no edit. Positive control that the clean result is
the check covering this file, not a check that misses it: re-inserting the second
blank line at that exact location makes `cargo fmt --all --check` fail with
precisely the reviewer-reported diff, after which the file was restored
byte-exact (`md5 bfdd351bc69dc64c37b7379b48bc7968`, unchanged).

**Cadence (criterion 3):** `PERMISSION_RECONCILE_INTERVAL = 60s`
(`mod.rs:101`). Justification: `permission.asked`/`permission.replied` carry no
sequence number, so a dropped frame is invisible even on a fully healthy SSE
connection (`client.md` R4; T07's confirmed finding, T09's evidence) — this loop
is a backstop for that one narrow risk, not a general staleness sweep. Sixty
seconds preserves the maximum undetected window and the REST request load this
codebase already accepted, and keeps the interval a clear, single place to
retune. It is deliberately the same value the transitional sweep used, because
the risk it covers is unchanged — what changed is that the cadence no longer
borrows the sweep's lifecycle, and the loop's request volume is now a subset of
what the sweep issued for identical permission coverage.

**Calibration:** delivery profile version 1 · contract / Review Frame version 2

**Passes:** 2
- **Pass 1** — found that `apply_permission_reconcile` advanced the shared REST
  `response_watermark` (`note_rest_response`) on every accepted completion, so a
  permission-only commit invalidated the sweep's own status/absence baseline,
  and the `CONTRACT` at that revision over-claimed the relation as
  bidirectional/field-disjoint when only one direction was true. Both were
  fixed: permission commits no longer call `note_rest_response`; ordering
  between the two permission REST writers is `PermissionLane::generation`,
  advanced on every *accepted* completion including a no-op `Current` and
  transport outcomes (`mapper_permission.rs:247`, `303`, not on `Stale`); resync
  invalidation of an in-flight permission fetch is preserved by capturing the
  route's pre-existing `response_watermark` into the permission token and
  guarding on it (`mapper.rs:1626`); the `CONTRACT` now states the true
  asymmetric relation (status/metadata commits invalidate older permission
  baselines; permission commits do not alter sweep baselines). Regression
  tests: `permission_reconcile_started_before_resync_cannot_overwrite_newer_truth`
  (`mapper_tests.rs:2194`), `first_permission_rest_commit_invalidates_an_overlapping_response`
  (`2231`), `permission_commit_does_not_invalidate_disjoint_sweep_status_baseline`
  (`2271`), plus the loop's end-to-end discovery test
  (`mod_tests.rs:673`).
- **Pass 2** — verified all three fixes against the final artifact and found no
  logic defect; its only finding was the criterion-7 formatting violation above.
- **Process note** — the loop was finished by a replacement implementer
  (`coder-t12b`) after the `sol` provider usage limit killed `coder-t12` moments
  before it could report. Nothing was redesigned: the committed diff is
  byte-identical to the snapshot taken at that failure
  (`evidence/T12-wip-unreviewed.diff`, md5 `21cd834001c1b2e8eedf0d1a4e628a06`),
  so the artifact the reviewer's pass-2 verdict covers is the artifact committed
  here; the replacement implementer's only action on the code was the
  non-mutating positive control described above.

**Residuals:** none above the line.

**Challenges:** the reviewer's Review Frame challenge, preserved in substance:
the frame mandates reusing an existing ordering owner *and* forbids a competing
generation, which forces the class-agnostic REST response watermark onto
permission fetches; a status/metadata commit can therefore still reject an
in-flight permission fetch. That is accepted rather than denied — the periodic
loop simply retries on its next pass, and the alternative (a permission-specific
generation) is exactly what the frame prohibits. Its write-side half is gone:
permission commits no longer advance the watermark, so what remains is a
read-side-only coupling, noted for the record and no longer actionable.

**Contested:** none — the reviewer and implementer agree the artifact conforms;
the loop's only disagreement was pass 2's criterion-7 finding, which was real at
the revision it reviewed and is resolved in the committed one.

**Rejected:** the reviewer's optional, explicitly non-finding suggestion to
rename `mapper_permission_tests::generation_bumps_on_every_locally_applied_mutation_only`
(its name understates the generation's expanded semantics but it still passes and
exercises only `on_asked`/`on_replied`). Not done deliberately: renaming reviewed
code invalidates the reviewed artifact for no correctness gain, and the name is
not wrong about what the test itself does. Recorded here rather than as deferred
work.
