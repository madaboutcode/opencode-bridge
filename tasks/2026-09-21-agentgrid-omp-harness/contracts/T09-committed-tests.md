# T09 — Focused committed omp verification suites

**Contract version** — 3

**Context** — goal: add the only committed tests for omp guarantees, expects violations, and failure behavior · who uses it: G6 and future maintainers · scale: transport, lifecycle, mapping, runtime, and header feature surfaces · criticality: release proof and regression defense

**Source authority** — corrected `PLAN.md` §§10–14, especially T01/G1, T4A/T9/G3A/G6/bound ownership; accepted `qa-plan-omp.md`; `docs/specs/dashboard/omp.md` R18–R24.1; delivery profile v1.

**Production reference** — as-landed Rust T2–T8 plus T4A APIs; T01/G1's accepted throwaway relay capture is the producer-sequencing evidence; test conventions in `crates/dashboard/tests/*`, `src/claude/*_tests.rs`, and `CLAUDE.md`, at run integration revision. Do not redesign production APIs in this task.

**Delivery profile** — run `delivery-profile.md` version 1

**Boundaries** — sole owner of new `crates/dashboard/tests/omp_*.rs` and new `crates/dashboard/src/omp/*_tests.rs` · may not edit production or existing tests. T6 mechanical fixture changes are already landed and are not T9 scope.

**Conventions** — every test must defend observable contract or uncertain boundary; deterministic/isolated/full-suite-safe; integration files have CONTRACT headers; no source-text/wiring/mock-echo assertions. Use real Unix sockets/time control where behavior requires it.

**Skills to read and apply** — `writing-unit-tests`, `code-quality`

**Gate** — report-only (refine-loop)

**Dependencies** — T03, T04, T04A, T05, T07, T08

## File tree

```text
crates/dashboard/tests/omp_ingress.rs
crates/dashboard/tests/omp_adapter.rs
crates/dashboard/tests/omp_runtime.rs
crates/dashboard/src/omp/path_tests.rs
crates/dashboard/src/omp/wire_tests.rs
crates/dashboard/src/omp/state_tests.rs
crates/dashboard/src/omp/mapper_tests.rs
# Fewer files are allowed only when every named surface remains covered and follows
# existing module test inclusion; no file outside these two glob families.
```

## Structural procedure

1. Map accepted T00 case IDs and every module CONTRACT guarantee/expect/failure to the smallest suite capable of observing it.
2. Prefer pure state/mapper unit tests for lifecycle/mapping matrices; use integration socket tests only for framing/concurrency/deadline/isolation; use runtime/render tests only for end-to-end behavior unavailable below.
3. Share bounded fixtures inside omp test modules only; no new production helper solely for tests.
4. Cover one representative ordinary path plus each distinct boundary/transition/precedence/failure; avoid data-row padding.
5. Run only new focused suites. Conductor, not T9 worker, owns fail-half on the pre-integration tree.
6. Keep the proof boundary honest: Rust suites inject/receive line classes and prove receiver gating/handling. They do not import or execute `dev/omp-extension/agentgrid-relay.ts`; T01/G1 capture alone proves the TypeScript producer emits hello then exactly one checkpoint on each connection.

## Behavioral contract

Committed tests must fail plausible regressions in:

- receiver accepts the four line classes and handles a supplied hello→checkpoint order, drops a checkpoint before hello, and maps each received checkpoint once; path precedence/non-socket safety; 64 KiB, 30-second idle, 32 clients, 128-byte id, 4096-byte cwd, required open-turn/tool start facts, malformed/slow/flood isolation. **Producer emission count/order is not a T09 Rust claim**; cite T01/G1 capture for initial/reconnect hello→exactly-one-checkpoint;
- pre-hello drop, fence-at-hello, checkpoint gate/first-live fallback, same-owner idempotence, old-owner late drop, silent close, owner-only exactly-once Gone, tombstone checkpoint/raw/bye block, fresh hello re-admission, 1,024 retired LRU/no age cap;
- checkpoint connect/reconnect/agentgrid-restart fold restore; exactly one T4A event/one Snapshot per checkpoint; epoch establishment and receipt freshness/activity even unchanged; atomic open turn/tools, usage/prompt/text/model/title/16-actions restore; files clear; missed history never replayed and current-turn file facts may be lost;
- every R22 mapped kind and fragment behavior; id-specific tool closure; turn-end no outcome; model-only provider request; generic task tool;
- every R22.2 drop and explicit absence of Permission/Question badge, assumed approval, parent field/linkage, subagent identity, body/cost/thinking/signature/image/system prompt leakage;
- 500-char content caps, 17th action drops oldest, one primary file fact per tool start/turn, shared 65th-tool and 1,025th-session refusal without eviction, bounded 32-slot ingress backpressure/closure, and existing unbounded core sink receiver-closed stop behavior (never a fabricated core saturation state);
- independent omp health, bind failure isolation, cleanup/shutdown, on/off labels, and atomic narrow omission without changing other pairs.

## Expected failures

Tests must use bounded timeouts and isolated temp sockets; failure output must not dump sensitive payloads. If production lacks required observable behavior, report a consequential implementation defect—do not weaken/rewrite the case, add a shim, or edit production.

## Must not

- No production, spec, run-document, existing-test, relay, or protocol edits.
- No source-string assertions, sleeps for ordering when synchronization exists, tautological mapper echoes, or duplicate parameter rows.
- Do not claim conductor fail-half or full-suite/toolchain green.
- Do not claim a Rust fixture that sends hello/checkpoint proves the TypeScript relay emitted that sequence; do not widen into relay executable tests or a second T01 boundary.

## Acceptance evidence

Run the exact focused new Rust suite targets after integration and record commands/results in the task gate report. Coverage ledger maps each listed receiver/adapter behavior and module CONTRACT failure to a test, and separately cites accepted T01/G1 capture for TypeScript initial/reconnect producer sequencing. Conductor separately records pre-integration fail-half.

## One-task commit instruction

After G6 review/focused suites pass, commit only new files under the two owned omp test globs in one T09 commit.

## Review Frame

**As of:** contract version 3

**Context:** Sole committed omp-specific regression suite.

**Expectations:** Require observable, deterministic coverage of transport, lifecycle, T4A replacement/freshness, mapping/drop, bounds, isolation, runtime, and header behavior; preserve the honest split where T01/G1 alone proves TypeScript producer sequencing.

**Depth:** Deep evidence review because weak, duplicative, or synthetic tests would leave release-critical guarantees undefended.

## Implementation gate criteria

- Sole-test ownership and no production edits.
- Observable, non-padding coverage of complete matrix.
- Deterministic focused evidence and honest fail-half ownership.
