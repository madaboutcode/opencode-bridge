# T03 — Long-lived listener and four-class decoder

**Contract version** — 3

**Context** — goal: accept bounded multiplexed omp JSONL and emit validated, connection-stamped four-class records · who uses it: T4 lifecycle registry · scale: 32 concurrent long-lived clients, 64 KiB lines, 30-second per-line idle deadline · criticality: hostile/malformed ingress must remain isolated

**Source authority** — `PLAN.md` §§3, 6–9, 11 T3, 12 G2, 13–14; `spec-delta.md` recovery-checkpoint amendment; `docs/specs/dashboard/omp.md` R19–R20, R23.

**Production reference** — structural listener/error/cleanup precedent `crates/dashboard/src/claude/listener.rs:78-462`; decoder containment precedent `crates/dashboard/src/claude/wire.rs:69-317`; current raw shapes `dev/omp-extension/PROTOCOL.md:34-279` as evidence only, revision `00dc226048ca2f072f10b3dcf1fe49edb2fa7aed`.

**Delivery profile** — run `delivery-profile.md` version 1

**Boundaries** — owns: new `crates/dashboard/src/omp/listener.rs`, `crates/dashboard/src/omp/wire.rs` · consumes T2 path seam; must not touch any other file

**Conventions** — module CONTRACT blocks; typed values only cross wire boundary; category-only diagnostics; std/Tokio/serde_json already present, no new dependency; listener owns bytes/accept/read, wire owns decode/field bounds, neither owns lifecycle semantics.

**Skills to read and apply** — `code-quality`

**Gate** — report-only (refine-loop)

**Dependencies** — T00, T01, T02

## File tree

```text
crates/dashboard/src/omp/listener.rs
crates/dashboard/src/omp/wire.rs
```

## Skeleton

```rust
// wire.rs
pub const MAX_LINE_BYTES: usize = 64 * 1024;
pub const MAX_RELAY_ID_BYTES: usize = 128;
pub const MAX_CWD_BYTES: usize = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ConnId(u64);
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OmpHello { pub relay_id: String, pub cwd: String, pub model: String, pub wire_title: Option<String>, pub created_at_ms: u64 }
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenToolFact { pub tool_call_id: String, pub name: String, pub action_or_args_fact: String, pub started_fact: u64 }
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsageTotals { /* input/output/cache read/cache creation/total */ }
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OmpCheckpoint { pub relay_id: String, pub turn_open: bool, pub turn_started_fact: Option<u64>, pub open_tools: Vec<OpenToolFact>, pub recent_actions: Vec<String>, pub usage_totals: UsageTotals, pub last_prompt: Option<String>, pub final_text: Option<String>, pub model: Option<String>, pub title: Option<String> }
#[derive(Debug, Clone, PartialEq)]
pub struct OmpRawEvent { pub relay_id: String, pub kind: String, pub fields: serde_json::Map<String, serde_json::Value> }
#[derive(Debug, Clone, PartialEq)]
pub enum OmpRecord { Hello(OmpHello), Checkpoint(OmpCheckpoint), Raw(OmpRawEvent), Bye { relay_id: String } }
#[derive(Debug, Clone, PartialEq)]
pub struct ReceivedRecord { pub conn_id: ConnId, pub received_at: std::time::Instant, pub record: OmpRecord }
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecodeError { MalformedJson, UnknownLineClass, MissingField, InvalidIdentity, BoundExceeded }
pub fn decode_record(line: &[u8]) -> Result<OmpRecord, DecodeError>;

// listener.rs
pub const MAX_CONCURRENT_CONNECTIONS: usize = 32;
pub const LINE_IDLE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListenerError { NoUserScopedPath, EndpointRefused, BindFailed }
pub struct OmpListener { /* UnixListener + owned path/identity + monotonic ConnId source */ }
impl OmpListener {
  pub fn bind() -> Result<Self, ListenerError>;
  pub fn run(self, sender: tokio::sync::mpsc::Sender<ReceivedRecord>, reporter: crate::health::OmpReporter) -> tokio::task::JoinHandle<()>;
}
async fn handle_connection(/* stream, ConnId, permit, sender */);
```

The listener receives the bounded `tokio::sync::mpsc::Sender<ReceivedRecord>` created by `OmpAdapter::channel`; its capacity is exactly `MAX_CONCURRENT_CONNECTIONS` (32), reusing the existing transport bound rather than introducing a new product number. Each connection awaits `send`, so the channel provides backpressure and holds at most one channel-capacity batch in addition to the bounded per-connection line buffers. This internal ingress channel is distinct from `HarnessAdapter::run`'s existing unbounded core `SessionEvent` sink.

## Behavioral contract

- **listener** — bind only T2-resolved endpoint; mark omp unavailable on bind failure without failing process/other harnesses. Assign one stable `ConnId` per accepted connection. Accept long-lived multiple-line connections under a 32-permit semaphore; a 33rd waits/refuses without evicting active clients. Send decoded records through the T05-created 32-slot bounded ingress sender and await capacity; receiver closure ends affected reads and the listener task without a second queue.
- **framing** — each newline-delimited UTF-8 JSON object is independently bounded to 64 KiB and must make progress/completion within a 30-second per-line idle deadline. Oversize, invalid UTF-8/JSON, or slow current line closes/drops only that connection; other connections continue. No unbounded buffer.
- **decode** — exactly `session_hello`, `snapshot`, native raw-event records, `session_bye`; no version/incarnation/sequence and no aliases. Validate required envelope fields; hello relay id non-empty ≤128 UTF-8 bytes and cwd non-empty ≤4096; missing/invalid values reject entire record category-only. Unknown extra fields may be ignored/held transiently but forbidden bodies/raw JSON never cross to core.
- **checkpoint** — decode only enumerated neutral fields; every open-tool fact requires a start fact, and one missing/invalid tool start rejects the entire checkpoint category-only rather than publishing a false partial replacement. `turn_open: true` requires `turn_started_fact`; `turn_open: false` may omit it and any supplied closed-turn start fact is not turned into an open turn. Do not derive or synthesize either timestamp. Do not derive attention, liveness, parent, files, cost, body, or display data. Content bounds owned by T5 remain untrusted here except transport/identity/cwd.
- **raw** — retain typed/allowlisted fields needed by T5 for native kinds without interpreting domain state. Unknown raw kinds may form a category-only drop result; they never become a fifth line class.
- **hello gating at ingress** — per connection, before a valid hello for a relay id, checkpoint/raw/bye for that id are dropped. This is an early transport guard; T4 remains authoritative for ownership/tombstones.
- **sink failure** — saturated/closed handoff ends the affected ingress/adapter path according to T5 integration, never buffers indefinitely or terminates process.

## Expected failures

Bind/path failure is omp-only unavailable. Accept/read/decode/timeout/oversize failures are category-only and client-scoped. Invalid hello creates no admission. A checkpoint with an open turn but no turn start, or any open tool without its start fact, is dropped whole with no partial state. Closed downstream stops listener task and triggers identity-checked cleanup.

## Must not

- No mapping, reducer, `SessionEvent`, lifecycle owner/tombstone, attention/display, core staleness, periodic work, parent linkage, path implementation duplication, or committed tests.
- Do not change T2 endpoint safety or other harnesses.

## Acceptance evidence

Throwaway clients demonstrate valid hello→checkpoint, pre-hello checkpoint drop, required tool start, open-turn-required/closed-turn-optional start handling, exact 64 KiB boundary, oversize, malformed UTF-8/JSON, idle/trickle timeout, and 32-client isolation while an independent valid client continues. Inspect only scoped behavior; no project-wide test/build.

## One-task commit instruction

After G2 passes, commit only `listener.rs` and `wire.rs` in one T03 commit; remove throwaways.

## Review Frame

**As of:** contract version 3

**Context:** Hostile-input containment and typed four-class ingress.

**Expectations:** Verify exact transport bounds, connection isolation, bounded handoff, hello gating, required checkpoint start facts, whole-record rejection without synthesis, forbidden-content exclusion, and category-only diagnostics.

**Depth:** Deep boundary review because malformed or slow clients must not cause leakage, partial checkpoint corruption, or cross-client failure.

## Implementation gate criteria

- File/symbol layering matches skeleton.
- Each R23 transport bound has exactly this owner.
- Failures isolate clients and reveal no content.
