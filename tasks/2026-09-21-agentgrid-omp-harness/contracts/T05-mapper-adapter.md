# T05 — Checkpoint/raw mapper and adapter shell

**Contract version** — 3

**Context** — goal: reduce admitted checkpoint/current raw facts through the sealed shared session-state path and publish whole snapshots/Gone · who uses it: core `HarnessAdapter` consumer and T9 tests · scale: shared 1,024 sessions/64 tools with adapter-local bounded fragments · criticality: semantic owner; fabrication/cross-session leakage is non-deferrable

**Source authority** — corrected `PLAN.md` §§1–3, 6–9, 11 T4A/T5, 12 G3A/G4, 13–14; corrected `decomposition.md`; `decisions.md` T4A approval; `spec-delta.md` recovery-checkpoint amendment; `docs/specs/dashboard/omp.md` R18, R20–R24.1; shared `client.md` R1.3–R1.8/R4 and `overview.md` R3–R3.4/R10.

**Production reference** — `crates/dashboard/src/claude/mapper.rs:17-126,417-1208` and `claude/mod.rs:24-83,414-760` for mapper/shell shape; sealed APIs `session_state/{events,registry,publication,machine}.rs`; `adapter.rs:18-48`; revision `00dc226048ca2f072f10b3dcf1fe49edb2fa7aed`.

**Delivery profile** — run `delivery-profile.md` version 1

**Boundaries** — owns: new `crates/dashboard/src/omp/mapper.rs`, `crates/dashboard/src/omp/mod.rs` · consumes T3/T4/T4A · must not change shared core, wire/listener/state, main/lib/health/mosaic, specs, or tests

**Conventions** — `HarnessKind("omp")`; raw wire never crosses module; mapper-rendered bounded content only; project identity via shared cache/fallback; one T04A `SessionCheckpointObserved` event is the checkpoint handoff; existing `PublicationShell` is the sole publication path; no new deps.

**Skills to read and apply** — `code-quality`

**Gate** — report-only (refine-loop)

**Dependencies** — T04, T04A, and accepted G0 artifact

## File tree

```text
crates/dashboard/src/omp/mapper.rs
crates/dashboard/src/omp/mod.rs
```

## Skeleton

```rust
// mapper.rs
pub(crate) struct OmpMapperState {
  turn_epoch: u64,
  tool_fragments: HashMap<ToolId, ToolFragment>,
  completed_tools: HashSet<ToolId>,
}
pub(crate) struct OmpIngressMapper { /* lifecycle route bindings retain admitted hello cwd/project, required model, optional title, creation fact + per-session mapper state; no projected session copy */ }
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MapperError { Unadmitted, Fenced, AtCapacity, SinkClosed }
impl OmpIngressMapper {
  pub(crate) fn new() -> Self;
  pub(crate) fn admit_hello(/* relay identity, hello facts, ConnId, project cache, registry */) -> Result<(), MapperError>;
  pub(crate) fn map_checkpoint(/* owning route, checkpoint, receipt time */) -> CanonicalEvent;
  pub(crate) fn map_raw(/* owning route, raw, receipt time */) -> Vec<CanonicalEvent>;
  pub(crate) fn publish_bye(/* owning route */) -> Result<(), MapperError>;
  // Ordered steps: lifecycle gate → checkpoint to one T04A event or raw to bounded facts → existing PublicationShell handoff → commit private bindings only after successful receipt.
}
fn render_action(/* native name + bounded args/intent */) -> String;
fn primary_file_fact(/* tool name + args */) -> Option<String>;
fn truncate_chars(text: &str, cap: usize) -> String;

// mod.rs
pub mod listener;
pub mod path;
mod mapper;
mod state;
pub mod wire;
#[cfg(test)]
mod mapper_tests;
#[cfg(test)]
mod path_tests;
#[cfg(test)]
mod state_tests;
#[cfg(test)]
mod wire_tests;
pub(crate) const KIND: HarnessKind = HarnessKind("omp");
pub const INGRESS_CAPACITY: usize = listener::MAX_CONCURRENT_CONNECTIONS;
pub struct OmpAdapter { input: tokio::sync::mpsc::Receiver<ReceivedRecord> }
impl OmpAdapter {
  pub fn channel() -> (tokio::sync::mpsc::Sender<ReceivedRecord>, Self) {
    // tokio::sync::mpsc::channel(INGRESS_CAPACITY)
  }
}
impl HarnessAdapter for OmpAdapter {
  fn kind(&self) -> HarnessKind;
  fn run(self: Box<Self>, sink: tokio::sync::mpsc::UnboundedSender<SessionEvent>) -> JoinHandle<()>;
}
```

Use existing `SessionRegistry`, `PublicationShell`, `SessionKey`, `CanonicalEventKind`, `SessionCheckpointObservation`, `CheckpointToolObservation`, `ObservedField`, `ObservedTurn`, `EventCause`, and adapter-private identity binding; do not introduce a parallel reducer/projection model. The listener-to-adapter channel is the internal bounded Tokio `mpsc` seam above. The core-facing sink is exactly the existing `HarnessAdapter` `UnboundedSender<SessionEvent>`; it has no saturation result, only receiver-closed send failure, so do not invent a core capacity or a second queue. The `#[cfg(test)]` declarations are the only T05 preparation for T09's exclusively owned new test files; T05 creates none, and conductor-owned fail-half may observe their absence before T09 integration.

## Behavioral contract

- **hello** — lifecycle admission plus project identity from cwd via `ProjectIdentityCache<GitDirResolver>` and documented degraded fallback; the route binding retains required hello model and optional hello title solely to resolve the following/current checkpoint fields, plus identity/project/creation facts needed for publication. Opens no turn, proposes no attention, and publishes nothing before gate.
- **checkpoint** — one current-owner/gate-accepted checkpoint maps to exactly one `CanonicalEventKind::SessionCheckpointObserved(SessionCheckpointObservation)` with `EventCause::ExternalObservation`, local receipt `observed_at`, and the mapper's established current turn epoch. Empty checkpoint tool/action arrays remain empty and therefore replace stale collections. Missing prompt/final text become `ObservedField::Clear`. Model resolves checkpoint value first, otherwise the required admitted-hello model; title resolves checkpoint value first, then admitted-hello title, and becomes `Clear` when neither exists. The descriptor/metadata/content `ObservedField`s for checkpoint-owned facts are therefore `Set` or `Clear`, never `Keep`; usage is set from checkpoint totals. An open turn uses its required decoded `turn_started_fact`; each checkpoint tool uses its required decoded `started_fact`; T05 copies these display/start facts and never synthesizes either timestamp. A closed turn does not become open from a stray start fact. The event carries no files. Apply that single event once through existing `PublicationShell::apply_and_publish_with`, producing one whole-state Snapshot. T04A—not an adapter override—advances receipt freshness/activity, atomically applies exact replacement/file clear, and preserves routing/identity/attention/unrelated state. Never create attention/badge or a Vec/partial checkpoint handoff.
- **raw mapping** — `turn_start` increments only this session's local epoch, emits `TurnStarted`, resets reducer-owned per-turn files; `tool_call` stores bounded fragment only/emits nothing; `tool_execution_start` joins fragment, emits `ToolStarted` with generic action and at most one primary file fact; `tool_execution_end` closes only named id via `ToolFinished`; user `message_start`, `before_agent_start`, `input` update last prompt only; assistant `message_end` emits metadata/model/text/usage companions, other roles only supported prompt/text evidence; `before_provider_request` model-only; `turn_end` emits `TurnEnded` with final text/no outcome distinction; task tool is identical generic mapping.
- **drops** — approval requested/resolved, null-id agent start/end, message/tool progress updates, bodies, costs, thinking, signatures, images, system prompts, unknown kinds map to no canonical event. Never emit `HumanAttentionRequested`, `RequiresHumanInput`, parent id, child identity, or inferred approval.
- **bounds** — adapter re-enforces 500-character user/model/prompt/action/text facts; T04A/shared reducer owns the 16-action ring and 64-open-tool refusal; one primary file fact per raw tool start remains per-turn scoped; registry refuses the 1,025th live session. Private fragments/completed ids remain bounded to active/recent lifecycle and are cleared on turn/session/fresh re-admission.
- **ordering/freshness** — use local receipt time, never source timestamp/sequence. Checkpoint stamps one T04A event at the established epoch; only an accepted raw `TurnStarted` advances afterward. Fenced-owner lines never reach mapper. Core alone derives stale/unknown; no adapter timer/heartbeat.
- **channels/publication** — T03 readers feed the adapter through the 32-slot bounded `mpsc::Sender/Receiver` and await capacity, so there is no unbounded ingress queue. Adapter outputs are whole `SessionEvent::Snapshot` or `Gone` over the existing `UnboundedSender<SessionEvent>`. Current-owner bye maps `SessionEnded` and exactly one Gone after successful enqueue. Current core enqueue cannot report saturation; its only failure is receiver closed, which stops the adapter promptly without ending the process. Any generic `PublicationSink` enqueue error is likewise terminal. Never add a buffering layer or falsely claim a bounded core sink.

## Expected failures

Project resolution uses documented uncanonicalized fallback and continues. Missing optional **raw-event** facts map to the raw kind's documented None/Keep behavior and are never guessed. Checkpoint-owned absence instead follows the explicit Set/Clear/fallback rules above; a checkpoint reaching T05 without required open-turn/tool start facts is an upstream contract violation and is dropped/asserted category-only, never repaired. Unknown/invalid fragments/end-without-start are no-op/category drops and never close another tool. Capacity/sink errors are category-only and session/adapter scoped as specified.

## Must not

- Do not alter shared session-state reducer/registry/publication, attention precedence, capacities, heartbeat/W, other adapters, specs, tests, or other task files.
- No second session model, parent/correlation/tree, badge, outcome guess, raw JSON/core leak, periodic snapshot, replay, or aliases.

## Acceptance evidence

Throwaway mapping walkthrough proves checkpoint maps to exactly one T04A event/one Snapshot with exact empty/clear/model-title-fallback replacement, copied required turn/tool start facts and no synthesized timestamps, epoch and receipt freshness, each mapped raw kind, every drop/no-badge path, future source timestamp ignored for order, one-primary-file/16/500 bounds, generic task behavior, bounded ingress backpressure, and core-sink close stop behavior. Inspection only plus scoped throwaway; no committed tests/project-wide run.

## One-task commit instruction

After G4 passes, commit only `mapper.rs` and `mod.rs` in one T05 commit; remove throwaways.

## Review Frame

**As of:** contract version 3

**Context:** Semantic boundary from admitted omp facts to sealed shared session state.

**Expectations:** Verify exact checkpoint Set/Clear/hello fallback, one T04A event, epoch and receipt ordering, complete raw map/drop matrix, content bounds, generic task treatment, fencing, publication failure, and no fabricated badges, outcomes, parentage, timestamps, or second model.

**Depth:** Deep mapping review because leakage or stale cross-owner projection is non-deferrable.

## Implementation gate criteria

- Single mapper owner and sealed core handoff.
- Full mapping/drop/failure contract.
- No invented state or structural additions.
