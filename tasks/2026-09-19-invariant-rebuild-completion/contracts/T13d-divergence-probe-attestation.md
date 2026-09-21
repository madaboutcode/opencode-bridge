# T13d — The divergence checker must consume the attestation rule (Milestone 4a, T14 precondition)

**Contract version** — 1 (sealed 2026-09-21). Dispatch: **unblocked** — this task is itself the
fix for the blocker that made T14's permission unsatisfiable.

**Review Frame (advisor, 2026-09-21, verbatim)** — Context: the deletion gate is currently
unsatisfiable because the checker interprets turn evidence differently from the certified path.
Expectations: consume the one typed latest-turn-evidence reading; `UnfinishedAssistant` alone may
attest open; `NonAssistant`/`Absent` must not become Running; preserve directional `UNDER-REPORT`
sensitivity, zero-write behavior, atomic/superseded handling, coverage accounting, and stderr-only
output; prove all typed cases and that a real reactive Idle/absent against attested-open REST still
blocks. Depth: focused but full on classification table, shared-source ownership, and
false-negative risk; no reactive-path/product behavior changes.

**Why this task exists** — the window run on the merged tip (`2652a8e`, 2026-09-21 17:1x) exposed a
defect in T13's checker that is *not* a product defect: the checker's REST-side probe still carries
the pre-T19 boolean collapse, so it manufactures `UNRESOLVED` for exactly the session shapes T19 v4
correctly reclassified as unknown. Measured consequences, both on the same build:

- `crates/dashboard/src/opencode/mod.rs:1463-1479` — `checker_probe_turn` maps
  `UnfinishedAssistant | NonAssistantMessage | Absent → CheckerRestObservation::Running`, while
  `mapper::observation_kind` (`opencode/mapper.rs:2203-2273`, T19 v3 Rule 1) attests openness only
  for `LatestTurnEvidence::UnfinishedAssistant` and returns `unavailable` for the other two.
- The server's own store, read for the eight ids the checker named: six have a newest non-assistant
  message (user / compaction), two have empty history, **none** has a wire-identified unfinished
  assistant message. All eight `UNRESOLVED` classifications are therefore untruthful on the REST
  side; `classify_divergence` (`mod.rs:619-643`) turns `rest=Running + maintained=Unknown` into
  `UNRESOLVED`, which T14's permission clause forbids from persisting.

Left alone, the clause is unsatisfiable and Milestone 4a parks forever on its own instrument. This
task restores agreement between the instrument that certifies the reactive path and the rule the
reactive path was certified under. It changes no product behaviour: the checker is read-only, writes
nothing, and is deleted by T14.

**Boundaries** — owns:

- `crates/dashboard/src/opencode/mod.rs` — `checker_probe_turn`, its doc comment (which currently
  records the stale bias as deliberate), and the `basis` string carried by an unattested REST
  observation.
- The checker's classification tests (wherever they live: `opencode/mod.rs` unit tests or
  `opencode/mod_tests.rs`) — including any test that pins the deleted collapse.

**must not touch** — the ingest path and its attestation rule (`mapper::observation_kind`,
`LatestTurnEvidence` handling, the mapper's tests); the reactive path (`run_sse_loop`,
`run_reconnect_resync`, its retry lane, the permission reconcile loop, `is_running`, epoch handling,
unknown-marker semantics); anything in `session_state`; the Claude adapter; the checker's
deletion (T14 owns that); `crates/opencode-client`'s typed reading (it is the shared source and is
already correct).

Required behavior:

1. **One typed source.** `checker_probe_turn` consumes `opencode_client::latest_turn_evidence` and
   maps only `FinishedAssistant → Finished` and `UnfinishedAssistant → Running`. An unattested
   reading (`NonAssistantMessage`, `Absent`) must **never** produce `Running`; it becomes
   `CheckerRestObservation::Unavailable(<reason>)`, the reason naming the shape that was seen.
2. **Attestation, not absence of a terminal message.** The distinction the checker must respect is
   the same one the ingest path respects: "the probe did not read a finished assistant message" is
   not evidence that a turn is open.
3. **Directional sensitivity preserved.** With an attested-open REST observation, `maintained ==
   Absent | Finished` still classifies `UNDER-REPORT` (the class that blocks deletion) and
   `maintained == Running` still classifies `AGREE`; with an attested-finished REST observation,
   `maintained == Running` still classifies `OVER-REPORT`. Unattested REST evidence classifies
   `INCOMPARABLE` and can never become `UNDER-REPORT`.
4. **Zero-write, stderr-only, superseded-first** — unchanged. `superseded` is still evaluated before
   every other class; the checker still mutates no state, health, permission or fence.
5. **Coverage states opportunity, not just blockers.** `successful_comparisons` counts only
   comparisons carrying attested REST evidence; unattested samples land in `incomparable`, and each
   sample line's `basis` names why the REST side was unattested — so "zero `UNDER-REPORT` across N
   attested comparisons" is distinguishable from "nothing attested". `unresolved_active` /
   `unresolved_persisting` keep their current meaning.

**Conventions** — repo `CLAUDE.md`: adapter-local reasoning stays adapter-local; `CONTRACT` blocks
stay in sync; spec R-numbers cited, never renumbered; `make build && make test && make clippy &&
make fmt` clean.

**Skills to read and apply** — `code-quality`.

**Acceptance — done when**:

1. The four typed readings are each proven by a test: `FinishedAssistant → Finished`,
   `UnfinishedAssistant → Running`, `NonAssistantMessage → Unavailable`, `Absent → Unavailable` —
   asserted through the classification the checker actually logs, not by source-text assertion.
2. The classification table is proven for unattested REST evidence: `maintained ∈ {Absent,
   Finished, Running, Unknown}` × `superseded ∈ {false, true}` yields `INCOMPARABLE` when not
   superseded and `SUPERSEDED` when raced — with no path from unattested evidence to
   `UNDER-REPORT`, `OVER-REPORT`, `AGREE` or `UNRESOLVED`.
3. The two directional regressions still block/flag as before: an attested-open REST observation
   against maintained Idle/absent yields `UNDER-REPORT`; an attested-finished REST observation
   against maintained Running yields `OVER-REPORT`.
4. Coverage accounting still distinguishes attested from unattested (`successful_comparisons` vs
   `incomparable`), and every sample line's `basis` still names its observation's provenance.
5. **Live corroboration on this machine** (read-only, authorized): the build under test is run
   `DASHBOARD_DISABLE_QUOTA=all agentgrid --json` against the live opencode2 server for at least two
   divergence passes; the eight session ids named in this contract's "Why" section — or their
   current equivalents if those sessions have since changed — appear as `INCOMPARABLE` with an
   unattested `basis`, `unresolved_persisting` is 0, and `under_report` remains 0 across the
   attested comparisons. Record the raw stderr lines in the gate report.
6. `make build && make test && make clippy && make fmt` all clean.

**Gate** — report-only (refine-loop), per the advisor's 2026-09-21 ruling: narrow in source scope
but full on evidence semantics; an instrument that authorizes safety-net removal independently
requires review. Depth per the Review Frame above.

**Dependencies** — after T13 (gated, `8408434`) and T19 v4 (gated, `f8fd0ae`). **Becomes T14's
precondition**, and amends what T14's permission clause can mean: `UNRESOLVED` is meaningful only
from comparable, attested REST evidence. T14 stays undispatched until this task gates **and** a
fresh post-fix window satisfies the amended conditions in one record. T17 is independent of this
task; Milestone 6 follows both deletions.
