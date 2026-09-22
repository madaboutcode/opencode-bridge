# T04A — Provider-neutral atomic checkpoint observation

**Contract version** — 2

**Context** — goal: add the one shared canonical event needed to apply a cooperative current-state checkpoint atomically and treat its receipt as explicit freshness evidence · who uses it: T05 omp mapper and existing `PublicationShell` · scale: one bounded event per accepted checkpoint, shared 64-tool/16-action/500-character capacities · criticality: release-critical freshness and no-fabrication seam; shared-core behavior for existing adapters must remain unchanged

**Source authority** — corrected `tasks/2026-09-21-agentgrid-omp-harness/PLAN.md` §§3, 6–9, 11 T4A, 12 G3A, 13–14; corrected `decomposition.md`; `decisions.md` inserted-T4A approval; `spec-delta.md` recovery-checkpoint amendment; `docs/specs/dashboard/omp.md` R20.1, R21.1, R22–R24.1; shared `client.md` R1.4/R1.7 and `overview.md` R3–R3.4.

**Production reference** — `crates/dashboard/src/session_state/events.rs` (`CanonicalEventKind`, `CanonicalEvent::freshness_at`, provider-neutral fact types), `machine.rs` (`SessionMachine::apply`, reducer-owned fields, `MAX_OPEN_TOOLS_PER_SESSION`, `MAX_RECENT_ACTIONS`, publication rules), and existing `PublicationShell::apply_and_publish[_with]` retry semantics at revision `00dc226048ca2f072f10b3dcf1fe49edb2fa7aed`.

**Delivery profile** — `tasks/2026-09-21-agentgrid-omp-harness/delivery-profile.md` version 1

**Boundaries** — owns existing `session_state/events.rs`, `events_tests.rs`, `machine.rs`, `machine_tests.rs`; may update existing `publication_tests.rs` only if needed to prove the unchanged handoff. No new file and no publication API change. Must not touch adapters, registry/publication production code, specs, or omp files.

**Conventions** — provider-neutral types only; canonical values are already bounded/rendered and contain no raw JSON; preserve all existing event/cause semantics; assert impossible internal state; module CONTRACT/GUARANTEES/EXPECTS/FAILURE/DOES NOT text must describe this seam. Existing test files are shared-core contract tests, not omp-specific tests.

**Skills to read and apply** — `code-quality`, `writing-unit-tests`

**Gate** — report-only (refine-loop)

**Dependencies** — T00

## File tree

```text
crates/dashboard/src/session_state/events.rs
crates/dashboard/src/session_state/events_tests.rs
crates/dashboard/src/session_state/machine.rs
crates/dashboard/src/session_state/machine_tests.rs
crates/dashboard/src/session_state/publication_tests.rs # optional proof only; production publication.rs forbidden
```

## Skeleton

```rust
// events.rs
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckpointToolObservation {
    pub id: ToolId,
    pub action: Option<String>,
    pub started_at: Timestamp,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionCheckpointObservation {
    pub descriptor: DescriptorObservation,
    pub turn: ObservedTurn,
    pub open_tools: Vec<CheckpointToolObservation>,
    pub recent_actions: Vec<String>,
    pub content: ContentObservation,
    pub title: ObservedField<String>,
    pub model: ObservedField<String>,
    pub usage: ObservedField<Usage>,
}

pub enum CanonicalEventKind {
    // existing variants unchanged
    SessionCheckpointObserved(SessionCheckpointObservation),
}

impl CanonicalEvent {
    pub fn freshness_at(&self) -> Option<Timestamp> {
        match &self.kind {
            CanonicalEventKind::SessionCheckpointObserved(_) => Some(self.observed_at),
            // every existing arm exactly preserves prior behavior
        }
    }
}

// machine.rs — inside existing SessionMachine::apply/reduce path
fn reduce_checkpoint_observation(
    state: &mut SessionState,
    checkpoint: SessionCheckpointObservation,
    event_epoch: u64,
    observed_at: Timestamp,
) -> ReduceOutcome;
```

The helper name may follow existing reducer naming, but the canonical variant and carried field partition are fixed. It is one event, not a vector/batch API.

## Behavioral contract

- **Explicit receipt evidence** — for this variant only, `freshness_at()` returns envelope `observed_at`. This is protocol-authorized checkpoint receipt evidence, not a generic observation fallback and not the wire/source timestamp. All existing variants retain exact freshness behavior.
- **Atomic replacement** — one `SessionMachine::apply` call replaces all and only checkpoint-owned neutral facts and produces at most one transition/publication. The carried turn fact replaces the prior open/closed turn at the event's established local epoch. `open_tools` and `recent_actions` replace their prior collections exactly, so empty vectors clear stale tools/actions; tool start facts are preserved. Resolved descriptor/title/model/usage and content observations replace their corresponding facts. No intermediate projection is observable.
- **Resolved field semantics** — for this event, absent prompt and final text arrive as `ObservedField::Clear`; model/title arrive already resolved by T05 from checkpoint then admitted hello and are `Set` or `Clear`; usage is the checkpoint total. `ObservedField::Keep` is valid only for a fact the checkpoint contract does not own. A `Keep` in any currently carried checkpoint-owned descriptor/content/metadata slot violates `events.rs` EXPECTS and is rejected/asserted rather than retaining stale data.
- **File loss contract** — clear `files_touched` as part of the same checkpoint replacement; the checkpoint cannot restore file facts. Subsequent raw `TurnStarted`/`ToolStarted` behavior remains unchanged.
- **Unrelated-state preservation/no synthesis** — preserve identity/routing and any attention/wait or other unrelated state; do not clear or create parentage, approval, human attention/waits, outcome, closure, or any state not carried by the event. Checkpoint tools are ordinary; no `RequiresHumanInput`.
- **Bounds** — `events.rs` EXPECTS checkpoint strings to be provider-neutral and ≤500 characters and the reducer must preserve that bound without amplification; T05 independently truncates/re-enforces before construction. Enforce existing `MAX_OPEN_TOOLS_PER_SESSION=64` without evicting an admitted tool when a 65th is encountered; retain only the reducer's newest 16 recent actions. Do not create a competing tool/action capacity.
- **Freshness/activity/publication** — every accepted checkpoint advances activity/freshness exactly once at receipt and returns one `Publication::Snapshot`, including a semantically/visibly unchanged checkpoint. Existing core uses that snapshot to derive W/Stale/Unknown; the event itself assigns no classification.
- **Handoff** — existing `PublicationShell::apply_and_publish[_with]` applies this single event once, retries a failed pending output without reapplying, and emits one `PublicationOutput::Snapshot`; no shell/publication API or pending model changes.
- **Compatibility** — OpenCode/Claude event construction, existing observations, external events, leases, heartbeats, dismissal, registry capacity, and source-timestamp semantics remain unchanged.

## Expected failures

- Wrong target/epoch or `Keep` in a checkpoint-owned slot follows existing registry/machine rejection/assertion discipline; this seam invents no recovery and never retains stale owned facts.
- Over-capacity tools produce existing bounded diagnostic/refusal semantics while retaining admitted tools; they do not abort the whole process or evict an existing tool.
- Sink enqueue failure remains the existing shell's pending-output path; retry publishes once without a second semantic application.
- Unbounded/unrendered content reaching this provider-neutral event violates `events.rs` EXPECTS and is rejected/asserted category-only according to the existing canonical-input discipline, never retained or silently expanded; T05 normally prevents it.

## Must not

- No generic receipt-time fallback, `EventCause` reinterpretation for existing variants, source timestamp ordering, adapter-side freshness override, second session model, batch/Vec checkpoint API, or publication API change.
- No attention/approval/identity/parent/outcome/terminal inference.
- No new files, omp-specific test cases/files, adapters, specs, registry changes, or unrelated reducer cleanup.

## Acceptance evidence

Focused existing-module tests prove: exact field replacement in one transition; empty tool/action collections clear stale values; absent prompt/text clear; resolved model/title set or clear and invalid owned-field Keep is rejected; unchanged checkpoint advances activity/freshness and emits one Snapshot; file facts clear while routing/identity/attention/unrelated state remains; 65th tool refusal/no eviction; 17th action drops oldest; 500-character contract remains bounded; wire/source time cannot control freshness; existing shell sink failure/retry applies this event once. Run only the focused existing test targets, not project-wide validation.

## One-task commit instruction

After G3A review/focused shared-core tests pass, commit only the owned existing session-state files in one T04A commit. Do not add test files or include omp adapter work.

## Review Frame

**As of:** contract version 2

**Context:** Sole provider-neutral atomic checkpoint and receipt-freshness seam.

**Expectations:** Verify exact owned-field replacement/clear rules, file clearing, required bounds, unrelated-state preservation, unchanged-checkpoint Snapshot, variant-only receipt freshness, apply-once retry, and zero publication/API or existing-adapter drift.

**Depth:** Deep shared-core review because stale retention, synthesis, or a generic freshness fallback violates release-critical ownership.

## Implementation gate criteria

- **Shape conformance** — exactly one provider-neutral canonical checkpoint event and no publication API widening.
- **Behavioral completeness** — exact owned-field replacement/clear semantics, atomic receipt freshness, file clear, bounds, unrelated-state preservation, no synthesis, and retry semantics all hold.
- **No structural additions** — existing adapters and all non-checkpoint canonical behavior remain unchanged.
- **Evidence** — provider-neutral focused tests only; no omp test ownership leak.
