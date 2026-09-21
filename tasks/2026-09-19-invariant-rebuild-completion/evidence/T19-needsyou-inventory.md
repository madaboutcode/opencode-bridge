# Inventory — the `NeedsYou` masking gap (T19 escalation, 2026-09-21, read-only)

Commissioned when T19's refine loop escalated. Answers: what fact could separate an
attention-bearing open turn with a **live** wait from a **stale/closed verdict**, and what the
smallest surface change would be. All facts carry `file:line`; read-only, no tree mutation.

## A. The masking, exactly

`SessionMachine::attention(&self, now)` (`session_state/machine.rs:1477-1502`) is a precedence
chain whose **first** branch is the wait:

- `machine.rs:1478-1482` — `if let Some(wait) = &self.state.active_human_wait { return
  AttentionState::NeedsYou { kind: wait.kind, turn_ended: wait.since }; }` — returns immediately.
- `machine.rs:1483` — `let liveness = self.state.liveness_basis();` runs **only after** that
  branch, so while a wait is active the open-turn/tool liveness is never computed. It is
  discarded by never being evaluated, not re-encoded.
- `machine.rs:1484-1492` — the `Running` branch that does carry liveness.
- `machine.rs:1493-1499` — a **second** `NeedsYou` source: `Phase::Idle { verdict: Some((kind,
  turn_ended)) }` returns `NeedsYou` with no open turn and no active wait.
- `machine.rs:1500-1502` — fallback `Idle`.

## B. What `NeedsYou` carries

`snapshot.rs:158-161`: `NeedsYou { kind: NeedsKind, turn_ended: Timestamp }`. No liveness basis,
no wait id, no `related_tool`, no open-turn flag. `turn_ended` is populated from two different
semantics — `wait.since` on the active-wait path (`machine.rs:1481`) and the terminal event's
own `at` on the closed-verdict path (`machine.rs:1310`, `:1315-1317`, read at `:1496-1498`) —
and nothing in the type declares which. **A consumer cannot distinguish the two cases.**

## C. What the removed heartbeat was covering

`SessionState::heartbeat_eligible` (`machine.rs:452-460`) = `event_started_turn_blocks ||
blocking_tool_exists`; `blocking_turn` (`:470-480`) and `blocking_tool_exists` (`:485-497`) are
lease-aware and false in `Phase::Idle`. **The predicate never inspects `active_human_wait`.**
So a permission-waiting session with an open turn/tool *was* eligible and was republished every
30 s (`publication.rs:600-631`, `freshness_at: heartbeat_at`), keeping it inside `W`; a
closed-verdict `NeedsYou` was **not** eligible. The lane therefore covered exactly the live
wait-bearing open turn — and T19 removes that cover.

## D. The false positive a blanket exemption would expose

Where a `NeedsYou` is cleared: `HumanAttentionResolved` id-matched
(`machine.rs:1278-1288`, matching only `w.related_tool == Some(&related_tool)`); `ToolFinished`
id-matched **and only on `Succeeded`** (`:1239-1253` — a `Failed` outcome does not clear it);
`TurnEnded` unconditionally (`:1322`) but it immediately installs
`Phase::Idle { verdict: new_verdict }` (`:1310`, `:1315-1317`); `TurnStarted` (`:1110`);
`ToolStarted` (`:1150`); observed turn transitions (`:1076`); `SessionEnded` drops the machine.

**So a `NeedsYou` is not always backed by an active wait.** Concrete sequence: a turn ends with
a permission/question terminal → the wait is cleared and `Phase::Idle { verdict: Some(kind) }`
is installed → `attention()` returns `NeedsYou` with nothing open and no wait, persisted until
a new turn starts. A blanket exemption would keep that historical verdict current forever,
because `W`'s age check is the only thing demoting it. A second shape: a wait correlated to a
tool that finishes `Failed` is not cleared, so with a still-`Running` turn and no further
events the badge persists on the strength of a wait whose tool is already gone (under `None`
lease, the turn fact never expires).

## E. Existing facts that could carry the distinction

Nothing already in the snapshot expresses "this attention is backed by an open turn/tool" or
"this wait is live". `HumanWait` (`machine.rs:383-390`: `kind`, `related_tool`, `since`, `text`,
`detail`) has exactly the needed correlation and is private to `session_state`; `Phase::Running`/
`TurnBasis` (`:327-331`) expresses open-turn backing and is private; `blocking_turn`/
`blocking_tool_exists` (`:470-497`) are the lease-aware current-liveness predicates and are
never surfaced on `NeedsYou`; `liveness_basis()` (`:502-522`) is called only inside the
`Running` branch (`:1483`). `LivenessBasis` exists in the snapshot only on
`Running`/`Stale` (`snapshot.rs:129-131`, `:163-167`). `SessionProjection`'s non-attention
fields (`machine.rs:585-598`) carry no marker. `idle_via_event` (`machine.rs:428`) surfaces
only inside `LivenessBasis`.

## F. Reach into `--json`

Serialized for a needs-you session: `state == needs_you` and `needs_kind` only
(`dto.rs:384-393`; `ClassificationDto { state, needs_kind, visible }` at `dto.rs:89-93`;
inventory core built at `comparable.rs:196-217`). `NeedsYou.turn_ended` is **discarded** by
`from_attention`; the wait's `since`/`related_tool`/`detail` are not in the snapshot; there is
no basis, no wait id, no open-turn flag, no needs-you timestamp. Global transport health is
present but process-global. **Today the JSON projection cannot separate (i) from (ii)** — but
because the classifier runs before DTO mapping, a rule expressed on the snapshot reaches both
projections without a wire change.

## G. Claude side

The same gap exists for Claude *before* T17: the lease is consulted only through
`LivenessBasis::category`, produced only in the `Running` branch (`machine.rs:1484-1492`), so a
`NeedsYou` attention never consults the lease. Claude's own lane (`claude/mod.rs:455`, `:536`)
used the same shared `heartbeat_eligible`, so a permission-waiting Claude session with an open
tool inside its lease was likewise republished every 30 s. **T17 behavior 5
(`contracts/T17-claude-lease-removal.md:103-106`) covers only an "already-open turn" and
explicitly says it must not change `Idle`/`NeedsYou`** — so it does not cover a
permission-waiting Claude session. The fix therefore belongs to the shared rule, and T17 must be
re-checked against it.

## H. Minimal surface options (enumerated, not recommended)

1. **Carry `LivenessBasis` on `AttentionState::NeedsYou`** — set in `machine.attention()` for
   both `NeedsYou` branches (`:1479` from `liveness_basis()`, `:1496` for the closed verdict,
   where `turn_open=false` makes `category` read `Idle`/`Unknown`), read through the existing
   `category(now)` in the W arm. Touches `snapshot.rs` (variant size — mind
   `clippy::large_enum_variant`, currently allowed on `PublicationOutput` but not necessarily
   here), `machine.rs:1477-1502`, `shell/reclassify.rs`. `SessionProjection`/`adapter_identity.rs`
   need no change (attention is copied whole, `adapter_identity.rs:47`). JSON unchanged unless
   serialization is wanted (then `dto.rs` + `SCHEMA_VERSION`, R13/R15). Sound because the fact is
   re-evaluated at render time, so an expired timed lease still demotes while an untimed open
   turn survives — the same rule as `Running`. Caveat to state: a wait correlated to an
   already-`Failed` tool on a still-`Running` turn would read `turn_open=true` and survive under
   a `None` lease.
2. **Single boolean on `NeedsYou`** (`backed_by_open_turn: bool`) — touches `snapshot.rs` +
   `machine.rs`. **Unsound for timed sessions**: a boolean decided at machine time cannot be
   re-evaluated at render time, so an expired Claude lease would stay exempt.
3. **Wait-activity timestamp on `NeedsYou`** — touches `snapshot.rs` + `machine.rs`. Unsound as
   a standing exemption: a new age bound would be a new threshold, which T19 forbids.
4. **Marker on `SessionProjection` only** — does not avoid `snapshot.rs` (`SessionSnapshot` is
   built by enumerating projection fields at `adapter_identity.rs:41-56`) and `reclassify`
   consumes `SessionSnapshot`.

## Closing

No fact already in `SessionSnapshot` can carry the distinction. The smallest new surface that
can is the **already-computed `LivenessBasis`**, carried on `AttentionState::NeedsYou` and read
through the existing shared `category(now)` judgment; a bare boolean or timestamp is unsound
because neither can be re-evaluated at render time. Any of these changes
`session_state`/`snapshot.rs`, which T19 declared read-only — the falsification this escalation
reports.
