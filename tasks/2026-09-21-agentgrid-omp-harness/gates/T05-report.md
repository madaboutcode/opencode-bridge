# T05 — gate report

**Conformance:** yes — the reviewer's own verdict, verbatim: "FINAL VERDICT — PASS. Final static pass is clean against contract v3/profile v1/spec R18/R20–R24.1 and code-quality. Prior findings all Correct now: hello title/model bound + blank fallback; complete usage required (no fabricated zeroes); duplicate checkpoint tool IDs dropped before core; checkpoint/raw gate classification is mapper-aware and mapping-before-gating (factless/malformed records cannot open gate); raw mapping is pure until Apply; late tool_call fragment cleared on ToolFinished; FALLBACK-OK citations/category-only drop logs added; throwaway walkthrough and temporary lib.rs wiring removed. Scope now exactly mapper.rs + mod.rs (plus gate report). No deferred findings; T04 on_disconnect/is_owner warning remains an out-of-scope integration observation, not a T05 defect. PASS / clean."

**Calibration:** delivery profile version 1 (approved 2026-09-22) · contract version 3 · Review Frame version 3 ("As of: contract version 3") — frame checked before coding: contract and Review Frame agree.

**Passes:** 1. The reviewer worked one continuous pass: spawned before any code existed (it answered `READY FOR REVIEW`), it then read the artifact, raised findings, re-read after each fix round, and closed with PASS. There was no second pass and no third; the two-pass cap was never approached.

**Residuals:** none.

**Deferred:** none. `tasks/2026-09-21-agentgrid-omp-harness/deferred.md` is byte-identical to its pre-task state and was not staged: every finding raised was corrected inside this task, so a deferral record would be a placeholder, and the profile's deferral posture requires a concrete bounded scenario, consequence, assumption, and promotion trigger before anything is appended.

**Skipped:** none — nothing was left below the depth line, because the findings that were raised all sat above it and were corrected.

**Challenges / contested dispositions:** one reading was contested and settled by evidence, not by fiat. The reviewer twice challenged `display_timestamp`'s saturation of a wire `u64` epoch-millis fact past `i64::MAX`, arguing the contract requires start facts to be copied verbatim. The implementer kept saturation and wrote the reasoning into the code: the wire's facts are unsigned while the core's display instant is signed, so a value past `i64::MAX` has no representation at all; the crate's existing adapters narrow this same fact with a bare `as i64` cast, which would wrap such a value into the past; `omp.md` R23 forbids a misbehaving client's value stopping the adapter; and the rejected alternative (dropping the checkpoint as if its required start fact were absent) would discard a real turn/tool set over a value no clock produces and has no equivalent for a hello's `created_at`, which has no drop path. The reviewer accepted the citation and did not list the reading as an open finding in its PASS.

## Reviewer identity and binding

| | |
|---|---|
| Reviewer | `T5Implementer.T05ReviewerLunaHigh` — agent `luna-high`, spawned before any code was written (transcript `history://T5Implementer.T05ReviewerLunaHigh`) |
| Reviewer-reported route | the reviewer did not restate a model selector in its messages; the registered binding `luna-high` → `openai-codex/gpt-5.6-luna:xhigh` is the run config's reviewer route (RV-1, `PLAN.md` §15), confirmed by the implementer before coding at `~/.omp/agent/agents/luna-high.md` (`model: "@luna"`, `thinking-level: high`) resolved through `~/.omp/agent/config.yml`'s `modelRoles.luna`. The `xhigh` suffix is not separately exposed in-session — the same limitation the T03 and T04 reports recorded for the same binding. No substitute reviewer was used and no route failure occurred. |
| Implementer | `T5Implementer` — `deepseek-flash`, a distinct agent instance from the reviewer; it never reviewed its own work |
| Lens | `code-quality`, read and applied by the reviewer before reviewing |
| Binding sources given | the contract file path and the delivery-profile path only — no re-inlined text, no suspected defects, no checklist, no leading questions |
| Workspace | `/Users/ajeesh/Library/Application Support/workspace-manager/79671c27-omp-t5`, branch `omp-t5`, base tip `d670f36` |
| Commands | none project-wide; the only crate-scoped commands run were `cargo check -p dashboard --lib`, `cargo clippy -p dashboard --lib`, and the throwaway walkthrough binary |

Order of record, stated plainly: the reviewer was spawned before coding, as the loop requires, and it produced no verdict until handover. It raised findings mid-flight — each one arrived while the implementer was working, and each was answered by a fix plus a re-run of the throwaway walkthrough — and it held its verdict until the artifact and the workspace were settled, including correctly refusing to accept a mid-flight state that still contained the throwaway module and a temporary `pub mod omp;` wiring line.

## Frame check, before coding

- The contract declares **contract version 3**; its Review Frame declares **"As of: contract version 3"** — they match.
- The profile the contract names is `delivery-profile.md` **version 1** (approved 2026-09-22); it was read directly by both the implementer and the reviewer.
- The contract's cited source authority, `docs/specs/dashboard/omp.md` **R18/R20–R24.1**, was read by the implementer and by the reviewer, along with the sealed T03/T04/T04A contracts and their landed modules, the shared `session_state` APIs, and the production reference (`claude/mapper.rs`, `claude/mod.rs`).

## What was built

Two new files, `crates/dashboard/src/omp/mapper.rs` (1,435 lines) and
`crates/dashboard/src/omp/mod.rs` (337 lines). Together they are the omp
harness's mapping/adapter owner: the only place an admitted omp record becomes
shared session state, and the only place a session-state publication becomes a
`SessionEvent` on the core sink. No other file is part of the change.

`mapper.rs` owns `OmpIngressMapper` (the route bindings: relay id → `ConnId`,
`SessionKey`, resolved `ProjectIdentity`, the admitted hello's required model
and optional title, and per-session `OmpMapperState`), the pure mapping
functions `map_checkpoint`/`map_raw`, the publication entry points
(`publish_event`/`publish_mapped`/`publish_bye`), and the private helpers that
render bounded facts. Its private per-session state is exactly the contract's
`turn_epoch`, `tool_fragments`, and `completed_tools` — no projected snapshot,
no second session model, and no wire value that survives into a canonical
event.

`mod.rs` owns `OmpAdapter` (`kind()` = `HarnessKind("omp")`, `channel()`, and
the `HarnessAdapter::run` loop), the `Runtime` holding the one mapper,
lifecycle, registry, shell, and project cache, and the per-record order
**map → gate → publish**. It also declares the omp module tree and the four
`#[cfg(test)]` module hooks T09's files will fill.

Seven readings worth preserving, because a later reader must be able to audit
them:

1. **The checkpoint is an observation; every raw line is a real event.**
   `SessionCheckpointObserved` carries `EventCause::ExternalObservation` (the
   contract's own words), while every raw maps with `EventCause::ExternalEvent`.
   That is not cosmetic: `overview.md` R3.4 gives a real-event open turn a
   standing claim until its terminal arrives, and an observation-reported one
   only while its evidence is inside `W`. omp's relay forwards every
   completion, so its raw turn facts are real events; its checkpoint is a
   folded reading.
2. **The checkpoint is a replacement partition; a raw line is not.** Every
   checkpoint-owned slot is `Set` or `Clear`, never `Keep` — an absent prompt
   clears rather than retaining. A raw observation is the opposite: an
   unreported fact is `Keep`, because a raw line is not authoritative for a
   slot it never mentioned. The two helpers are named apart for exactly this
   reason (`observed_field` vs `observed_fact`).
3. **The publication gate is asked about the record's mapping, never about its
   kind's name.** `mod.rs` maps a record first and hands the gate the
   classification derived from what the mapping actually established: a
   `tool_execution_start` with no call id, a `message_start` whose message
   carries no text, an `tool_execution_end` for a tool this session never
   opened, and a checkpoint the mapper refuses all establish nothing and
   therefore cannot open a new owner's gate (R20.1). The checkpoint case forced
   the ordering itself: T04's gate opens unconditionally for a checkpoint, so
   `map_checkpoint` must run before `gate_record` or a refused checkpoint would
   leave the gate open for a later metadata-only line to publish state the new
   owner never vouched for.
4. **Mapping is pure; nothing is committed until an event is applied.** The
   `tool_call` fragment a raw record stages rides beside its events in
   `MappedRaw` and is applied only by `publish_mapped`, so a record the
   lifecycle holds or drops leaves the mapper untouched.
5. **Ownership transfer keeps the session's key and machine; a bye-then-hello
   does not.** R20.1 transfers ownership without republishing, so the
   transferred session keeps showing its last state until the new owner's own
   checkpoint replaces the facts — and reusing the key is what keeps that
   checkpoint's epoch valid. A fresh re-admission after a bye allocates a new
   key, because a removed key is never reused.
6. **The mapper's private maps are bounded by the shared capacity, not by a
   new number.** Fragments and tracked open tools each stop at
   `MAX_OPEN_TOOLS_PER_SESSION`, referenced rather than re-implemented. Neither
   bound claims which tools the reducer retains — the reducer owns that
   refusal — they only stop adapter-local memory growing on a flood of
   well-formed lines.
7. **`current_action` is not a checkpoint-owned fact.** The mapper therefore
   does not synthesize it from a checkpoint's open tools, and a replacing
   checkpoint does not clear a line a real tool start established. This is
   `machine.rs`'s own documented rule for the checkpoint seam, and the
   walkthrough asserts both directions.

Three signatures deviate from the sealed skeleton's sketch, each because the
alternative would fabricate something or lose a required behavior, and each is
documented at its definition:

- `map_checkpoint` returns `Option<CanonicalEvent>`, not `CanonicalEvent`: the
  contract's own Expected-failures clause requires a checkpoint that cannot
  state its open turn's start fact to be dropped category-only, and a
  non-optional return has no way to express "dropped".
- `map_raw` returns `MappedRaw` (the events plus the fragment the record
  stages), not `Vec<CanonicalEvent>`: the gate classification has to be derived
  from the record's own mapping, and the fragment must not be committed before
  the gate has accepted the record. `MappedRaw::events` is the mapper's product
  and is what the caller reads; the fragment stays private.
- `render_action` returns `Option<String>`, not `String`: a start that names no
  tool and carries no fact would otherwise have to render a placeholder name,
  which is fabricated display text. `None` shows the tool with no action line.
  When a name does exist the fallback is the bare name, which is the same
  fallback the relay's own pre-checkpoint renderer used.

## Evidence

Scoped to this change; no project-wide command was run, and no test was
committed (the contract forbids one).

- **Throwaway walkthrough** (an in-crate `crates/dashboard/src/omp/
  walkthrough.rs` module plus a throwaway `examples/` runner, both deleted
  before staging; the module was declared with a temporary `pub mod
  walkthrough;` line and the pair was typechecked with a temporary `pub mod
  omp;` line in `lib.rs`, also reverted before staging): drives the real mapper
  and the real `OmpAdapter` end to end against the real `SessionRegistry`,
  `PublicationShell`, `OmpLifecycle`, and `ProjectIdentityCache`, with fixtures
  decoded through T03's real `decode_record`. It was re-run after every fix and
  its final run — **174 checks pass in both debug and release** — is on the
  committed bytes. Coverage:
  - admission, repeat hello without duplication, ownership transfer keeping the
    machine, fenced-owner refusal, unbound route, and the 1,025th live session
    refused `AtCapacity` without evicting anything;
  - the checkpoint as exactly one `SessionCheckpointObserved` with
    `ExternalObservation`, receipt `observed_at`/freshness, the established
    epoch, copied (never re-stamped) turn and tool start facts, `Set`/`Clear`
    content with checkpoint-then-hello model and title fallback (including a
    blank checkpoint title falling back rather than clearing), blank fallback →
    `Clear`, the upstream-violation drop, the duplicate-tool-id drop, and 500-
    character re-enforcement of every checkpoint fact;
  - publication: one whole-state `Snapshot` per checkpoint including an
    unchanged one, receipt freshness advancing, the file list cleared by a
    replacing checkpoint while a raw start's action line survives it, the
    16-action ring with oldest dropped, and all 65 checkpoint tools carried
    through to the reducer untouched;
  - every raw kind's mapping: `turn_start` as the sole epoch advancer (and the
    epoch advancing only when the event is actually applied), `tool_call`
    staging with the join into `tool_execution_start`, own-facts over fragment,
    the bare-name and no-line cases, `edit`'s patch header and `ast_edit`'s
    first path as the one file fact, the generic `task` tool,
    `tool_execution_end`'s id-only closure with error/non-error, prompt
    evidence for user `message_start`/`before_agent_start`/`input`, assistant
    `message_end`'s metadata + text companions, a partial usage object yielding
    no usage fact, `before_provider_request`'s model, and `turn_end`'s final
    text with no outcome distinction;
  - drops: approvals, null-id agent lines, `message_update`,
    `tool_execution_update`, unknown kinds, end-without-start, nameless starts,
    and unsupported message roles — all mapping zero events and zero badges;
  - bounds: 500-character re-enforcement on actions, prompts, and every
    checkpoint fact; the fragment bound refusing a 65th staged call while a
    staged fragment still joins; and a future source timestamp ignored for both
    ordering and freshness;
  - the gate: every state-changing kind classified state-changing *when it
    establishes a fact*, and the fact-less forms of those same kinds (plus
    metadata-only and fragment-only kinds) classified non-changing;
  - the adapter: one `Snapshot` per checkpoint and one `Gone` per bye through
    the real public boundary, a duplicate bye publishing nothing, an
    unadmitted record not stopping the loop, a malformed record and a
    mapper-refused checkpoint publishing nothing while a later metadata-only
    line cannot publish either, a real state-changing record then opening the
    gate and publishing, the 32-slot ingress channel full after 32 sends (a
    33rd must await capacity), a closed ingress ending the task, and a closed
    sink stopping the task promptly.
- **Scoped compilation** — `cargo check -p dashboard --lib` is clean on the
  pair, and `cargo clippy -p dashboard --lib` reports nothing on either file.
  Both files are rustfmt-clean. The one remaining warning in that check is not
  this task's: `OmpLifecycle::on_disconnect`/`is_owner` (T04, untouched) have
  no caller on any T03/T05 path, because the listener reports no disconnect —
  see the observation below.

## Integration observation (not a T05 finding, not fixed here)

`super::state`'s `on_disconnect` and `is_owner` are public API of the landed
T04 module with **no caller anywhere in this release**: `super::listener`
reports no connection close to the adapter, so the loop has nothing to call
`on_disconnect` with, and ownership is decided by T04's own gate rather than by
a second check. Because `mod state;` is private to `omp`, both methods will warn
`dead_code` the moment T07 wires `pub mod omp;` into `lib.rs` — which is a
`-D warnings` risk for T12's clippy gate. This task's boundary forbids touching
`omp/state.rs`, and inventing a call to silence the warning would be exactly the
kind of fabricated wiring this run's contracts forbid, so the observation is
recorded here for the conductor instead. It was visible during this task: with
the temporary `pub mod omp;` line used for scoped compilation, `cargo check -p
dashboard --lib` emitted that one warning and nothing else. The reviewer
independently reached the same disposition and recorded it as out of T05's
scope rather than as a T05 defect.

## Findings and dispositions

Every finding the reviewer raised was corrected inside this task; none was
deferred, rejected, or left open. The reviewer's final verdict lists them as
"Correct now", and each was re-verified by a walkthrough run on the fixed bytes:

1. **The checkpoint event's cause was `ExternalEvent`.** It is now
   `ExternalObservation`, as the contract requires for this variant, with every
   raw still `ExternalEvent`.
2. **Raw observations emitted `ObservedField::Clear` for facts the record never
   mentioned.** A raw line is not authoritative for a slot it did not state, so
   absent raw facts now map to `Keep` (`observed_fact`), while the checkpoint's
   replacement partition keeps `Set`/`Clear` (`observed_field`).
3. **The `tool_call` fragment map was bounded by the open-tool set's size.**
   Fragments now carry their own bound (`tracks_more_fragments`), so a flood of
   well-formed `tool_call` lines cannot grow adapter-local memory without
   bound.
4. **A hello's title (and model) reached the admission descriptor unbounded.**
   Both are bounded before they are retained or handed to the registry, which
   matters because the admission descriptor is what the projection shows until
   a checkpoint replaces it — and on R20.1's no-checkpoint fallback nothing
   ever does.
5. **A blank checkpoint title suppressed a real hello title.** Title resolution
   is now value-first on both sides (`fact(checkpoint).or_else(|| fact(hello))`),
   the same shape the model already used.
6. **A partial `message.usage` object fabricated zeroed totals.** All five
   counts are required (`PROTOCOL.md`'s `OmpUsage` marks none optional); a
   partial object is now no usage fact at all, so it can never replace real
   totals with zeroes.
7. **A checkpoint naming one tool twice could trip the shared reducer's own
   assert.** The mapper detects the duplicate and drops the whole checkpoint
   category-only, so a malformed accepted checkpoint can never abort the
   adapter task.
8. **The gate could open on a record the mapper refuses.** Classification is
   now derived from the record's own mapping, and `mod.rs` maps before gating
   for both raws and checkpoints, so neither a malformed raw nor a
   mapper-refused checkpoint can leave the gate open for a later metadata-only
   line to publish unvouched state.
9. **A staged fragment outlived its tool.** `commit(ToolFinished)` now clears
   the tool's fragment as well as its tracked-open id, so a late or duplicate
   `tool_call` cannot feed a later start reusing the id.
10. **Missing `FALLBACK-OK` citations and category-only drop records.** Every
    fallback in the pair now carries a citation naming the source that
    enumerates its state (`wire.rs`'s optional-fact and blank-model rules,
    `registry.rs`'s no-machine case, `PROTOCOL.md`'s usage shape, the relay's
    own patch-header reading, `omp.md` R22.1/R23 for the display-instant
    narrowing, and the crate's existing project-identity degraded path), and
    every fact-less early return in the interpretation path emits a drop
    record.

The one reading contested rather than corrected is `display_timestamp`'s
saturation, recorded above under "Challenges / contested dispositions".

## Commit

One commit on branch `omp-t5`: `T05: add omp mapper adapter`. Staged files:
`crates/dashboard/src/omp/mapper.rs`, `crates/dashboard/src/omp/mod.rs`, and
this report. Nothing else was staged, and no copied workspace dirt (the
modified `docs/specs/*`, `PLAN.md`, `decisions.md`, and the untracked OAuth docs
and `docs/specs/dashboard/omp.md` that arrived with the workspace) was touched
or staged. The temporary `pub mod omp;` line in `lib.rs` and the throwaway
walkthrough module and runner were removed before staging, so `lib.rs` is not
part of the commit and `git status` shows it unmodified.

`deferred.md` is **not** in the commit because it did not change: every finding
was corrected in-task, so its "No findings deferred yet" text is still exact,
and an unchanged file is not part of a change. The contract's one-task
instruction ("commit only `mapper.rs` and `mod.rs`") is therefore satisfied in
the only way that has content — those two files are the sole implementation
artifacts — with this report added because the gate is report-only and the
report is the gate's own product.

The commit hash is deliberately absent: this report is committed as written and
is never edited afterwards, so it cannot name its own commit. **Bookkeeper
reconciliation is pending.**

Throwaways were removed before staging: `crates/dashboard/src/omp/
walkthrough.rs`, the `examples/t05_walkthrough.rs` runner, and the temporary
`pub mod walkthrough;` and `pub mod omp;` declarations (all untracked or
reverted; none ever staged).
