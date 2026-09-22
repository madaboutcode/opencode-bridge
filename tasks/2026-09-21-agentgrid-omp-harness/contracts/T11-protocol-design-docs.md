# T11 — As-built design and four-class protocol prose

**Contract version** — 2

**Context** — goal: document the as-built module CONTRACT and relay wire after successful live smoke · who uses it: maintainers and future contract reviews · scale: two authoritative prose files · criticality: prevents protocol/design drift; prose-only

**Source authority** — as-built integrated T1–T10 plus T4A behavior; corrected `PLAN.md` §§1–3, 6–9, 11 T11, 12 G8, 13–14; `decisions.md` T4A approval; `spec-delta.md` recovery-checkpoint amendment; `docs/specs/dashboard/omp.md` R18–R24.1. Existing PROTOCOL v0.3 is raw-shape evidence only until replaced.

**Production reference** — integrated `crates/dashboard/src/omp/{path,listener,wire,state,mapper,mod}.rs` CONTRACT blocks, provider-neutral `session_state` checkpoint CONTRACT from T4A, and `dev/omp-extension/agentgrid-relay.ts`; H4 evidence named in PLAN T11. Revision is the integrated T10 commit, not pre-run HEAD.

**Delivery profile** — run `delivery-profile.md` version 1

**Boundaries** — owns only `crates/dashboard/src/omp/DESIGN.md` and `dev/omp-extension/PROTOCOL.md`, prose. Must not touch any `.rs`, `.ts`, spec, test, or other run file.

**Conventions** — DESIGN component contracts mirror module CONTRACT/GUARANTEES/EXPECTS/FAILURE/DOES NOT and cite stable R-numbers; protocol distinguishes verified evidence from normative relay behavior; no historical/superseded promise survives.

**Skills to read and apply** — `code-quality`

**Gate** — report-only (refine-loop)

**Dependencies** — T10

## File tree

```text
crates/dashboard/src/omp/DESIGN.md
dev/omp-extension/PROTOCOL.md
```

## Ordered prose structure

### `omp/DESIGN.md`
1. Authority/status and problem model: cooperative push, checkpoint plus raw, no history replay.
2. Layer stack and ownership: `path` → `listener`/`wire` → `state` → `mapper`/`mod` → T4A provider-neutral `SessionCheckpointObserved`/sealed shared session state → core; health/runtime/mosaic outside adapter.
3. Invariants and state ownership: relay id, ConnId owner fence, checkpoint gate, receipt order, local epoch, exactly-one atomic checkpoint event, no adapter freshness override, no second session model.
4. One component section per `path.rs`, `listener.rs`, `wire.rs`, `state.rs`, `mapper.rs`, `mod.rs`: exact guarantees, expects, failure behavior, and does-not-own list synchronized to code; link the shared T4A CONTRACT rather than duplicating its reducer internals.
5. Bounds ownership table exactly once: T3 transport; T4 retired LRU; T4A shared tool/action checkpoint enforcement; T5 content/internal ingress/core-sink closure; shared reducer live capacity; relay stripping.
6. Recovery/loss/terminality/health/no-fabrication limitations, T4A atomic receipt-freshness seam, and R18–R24.1 traceability.

### `PROTOCOL.md`
1. Scope, direction, user-scoped socket precedence, UTF-8 JSONL, multiplex key, 10-second reconnect.
2. Common envelope and exactly four line classes: `session_hello`, one neutral `snapshot` immediately after each initial/reconnect hello, native-named raw event, `session_bye`.
3. Exact hello/checkpoint field tables, bounds, optionality, and checkpoint exclusions.
4. Native raw event tables for forwarded kinds and stripped subfields; explicitly source-dropped update/progress kinds.
5. Fold-before-forward, disconnected folding, fresh reconnect checkpoint, no queue/replay/backfill/periodic snapshot/heartbeat.
6. Admission/ownership/bye behavior from receiver perspective without inventing version/sequence.
7. Raw evidence appendix including spike-H4 shapes: `tool_execution_update`; `after_provider_response`; `agent_end { messages, willContinue }`; `attribution: "agent"`; task `tool_result.details.progress/async`. Mark shapes outside v1 forwarding/mapping accurately.
8. Security/content exclusions, independent child streams/no parent field, accepted loss limits.

## Behavioral contract

Both documents describe exactly the implemented four-class contract and all R18–R24.1 ownership/failure rules. PROTOCOL uses native omp names only. Neutral checkpoint lists turn/open tools/16 actions/usage/prompt/text/model/title and excludes attention/parent/files/cost/bodies/thinking/signatures/images/system prompt. DESIGN states that the mapper emits exactly one T4A `SessionCheckpointObserved` with receipt freshness through the existing publication shell, while all other core reducer semantics and W/Stale/Unknown classification remain shared/core-owned.

## Expected failures

Any disagreement between code CONTRACT and spec is reported as a delta proposal/blocker; do not silently “fix” spec or code. Stale `/tmp`, 5-second snapshot, 15-second Current/Unavailable, parent mapping, aliases, 20-action, heartbeat, periodic/per-change snapshot, or progress-stream text is a task failure.

## Must not

- **Prose only:** no Rust, TypeScript relay logic, tests, specs, diagrams, or other docs.
- Do not describe unimplemented version/incarnation/sequence, replay, history, badges, approval mapping, parentage, distribution packaging, or inferred state.
- Do not modify stable R-numbers.

## Acceptance evidence

Document/structure audit maps every module CONTRACT and R18–R24.1 clause to prose; search confirms obsolete terms/promises removed or explicitly historical evidence; task diff contains exactly two Markdown files and zero `.rs`/`.ts`. No build/test claim.

## One-task commit instruction

After prose/spec audit passes, commit only the two owned Markdown files in one T11 commit.

## Review Frame

**As of:** contract version 2

**Context:** As-built design and wire authority for maintainers.

**Expectations:** Match every module CONTRACT and R18–R24.1 rule, four-class protocol, T4A ownership, bounds, recovery/loss, failure behavior, native names, and exclusions; remove superseded promises without changing code or specs.

**Depth:** Deep traceability review because stale protocol prose would reintroduce rejected behavior in future work.

## Implementation gate criteria

- Exact ordered prose structure and as-built authority.
- Full four-class/recovery/loss/failure traceability.
- Prose-only two-file boundary.
