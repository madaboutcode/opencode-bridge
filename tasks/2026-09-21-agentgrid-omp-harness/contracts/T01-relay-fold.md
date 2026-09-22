# T01 — Reshape relay to checkpoint plus raw

**Contract version** — 2

**Context** — goal: make the omp extension the stateful, neutral checkpoint and bounded raw-event producer · who uses it: T3 decoder and live G1/G7 scenarios · scale: one fold/socket client per extension invocation, reconnect every 10 seconds · criticality: release-critical source boundary; failure must isolate omp

**Source authority** — `PLAN.md` §§1–3, 6–9, 11 T1, 12 G1, 14; `spec-delta.md` recovery-checkpoint amendment; `docs/specs/dashboard/omp.md` R18–R19, R22, R22.2–R24.1.

**Production reference** — `dev/omp-extension/agentgrid-relay.ts:13-647` (existing fold/socket/handlers, structurally reshaped) and `dev/omp-extension/PROTOCOL.md:34-279` (raw payload evidence only) at revision `00dc226048ca2f072f10b3dcf1fe49edb2fa7aed`.

**Delivery profile** — `tasks/2026-09-21-agentgrid-omp-harness/delivery-profile.md` version 1

**Boundaries** — owns: `dev/omp-extension/agentgrid-relay.ts` in full · must not touch: `PROTOCOL.md` (T11), Rust, specs, QA plan, or tests

**Conventions** — preserve native omp field/event names; errors never affect omp execution; no unnecessary allocation/copy in the event path; neutral fold only. Existing protocol prose is evidence, not current contract.

**Skills to read and apply** — `code-quality`

**Gate** — report-only (refine-loop)

**Dependencies** — none

## File tree

```text
dev/omp-extension/agentgrid-relay.ts
```

## Skeleton

```typescript
const RECONNECT_MS = 10_000;
const MAX_RECENT_ACTIONS = 16;
const MAX_TEXT_CAPTURE = 500;

function ompSocketPath(env: NodeJS.ProcessEnv): string | null;
function truncate(text: string, max: number): string;
function extractText(content: unknown[]): string;
function stripRawEvent(kind: string, event: unknown): Record<string, unknown> | null;

interface OpenToolFact {
  tool_call_id: string;
  name: string;
  action_or_args_fact: string;
  started_fact: number;
}
interface SessionState {
  session_id: string;
  cwd: string;
  model: string;
  wire_title: string;
  created_at: number;
  turn_active: boolean;
  turn_started_at: number | null;
  active_tools: Map<string, OpenToolFact>;
  recent_actions: string[];
  final_assistant_text: string;
  last_user_prompt: string;
  usage: { input_tokens: number; output_tokens: number; cache_read_tokens: number; cache_creation_tokens: number; total_tokens: number };
}
function freshState(): SessionState;
function checkpoint(state: SessionState): Record<string, unknown>;
function foldEvent(state: SessionState, kind: string, event: unknown): void;

class RelaySocket {
  connect(): Promise<boolean>;
  write(msg: Record<string, unknown>): boolean;
  end(): void;
  get connected(): boolean;
}

export default function agentgridRelay(pi: ExtensionAPI): void {
  // 1. Maintain one invocation-local fold and one relay id.
  // 2. On successful initial/reconnect connect, write hello then one fresh checkpoint synchronously.
  // 3. For each subscribed event: fold first, strip forbidden bodies, then forward one native-named raw line.
  // 4. While disconnected, keep folding and retry at 10-second intervals; never queue raw lines.
  // 5. On graceful shutdown, send bye if possible, stop retry, and close.
}
```

Names may stay aligned with existing `snapshot()`/helpers where equivalent, but the final structure must expose one checkpoint builder and one fold-before-forward path; do not retain two competing serializers.

## Behavioral contract

- **Socket resolution** — `AGENTGRID_OMP_SOCKET` non-empty value → `$XDG_RUNTIME_DIR/dashboard-omp.sock` → `$HOME/.local/state/dashboard/omp.sock` → disabled; `/tmp` only when explicitly supplied by the env override.
- **Connection sequence** — every successful initial or reconnect emits one valid `session_hello`, immediately one and only one `snapshot` checkpoint, then only subsequently observed raw live lines. Failed writes mark disconnected; no queued line is later replayed.
- **Fold** — update before forwarding every accepted event, even disconnected. Checkpoint contains relay id/cwd/created-at identity; turn-open/start fact; every currently observed open-tool neutral fact; newest 16 action facts; cumulative usage; last prompt/final text; optional model/title. It contains no attention/liveness/needs-you, parent, files, cost, outputs, thinking, signatures, images, system prompts, or rendered display line. The relay does not own or enforce the 64-open-tool capacity: T04A/shared `SessionMachine` alone refuses the 65th without eviction, and T05 revalidates all adapter-facing content.
- **Raw allowlist** — subscribe/forward native names `turn_start`, `turn_end`, `message_start`, `message_end`, `before_agent_start`, `input`, `tool_call`, `tool_execution_start`, `tool_execution_end`, `before_provider_request`, `tool_approval_requested`, `tool_approval_resolved`, `agent_start`, `agent_end`. Preserve verified fields and native names; provider request forwards model only; tool/provider output/message bodies are removed.
- **Dropped at source** — never subscribe/forward `message_update` or `tool_execution_update`; no `tool_result` body stream. Approval and agent records are forwarded without invented result/id so adapter can drop them.
- **Shutdown/failure** — graceful `session_shutdown` attempts one `session_bye`, stops reconnect, closes. Transport failure is swallowed inside relay mechanics, keeps fold active, and retries after 10 seconds; it never affects omp or fabricates a terminal.
- **Independence** — each invocation generates its own ≤128-byte UUID relay id. No parent field is serialized on hello/checkpoint/raw/bye; a child invocation is a separate stream.

## Expected failures

- No resolvable user-scoped path leaves monitoring disabled without an omp error.
- Connect/write error clears connection state; events during outage update fold but are not queued.
- Missing optional title/model/text remains absent/null per envelope convention, never guessed.
- Oversized/dangerous raw bodies are stripped before serialization; downstream still re-enforces all bounds.
- A checkpoint carrying more open-tool facts than the shared reducer admits remains structurally valid relay output; downstream applies the existing 64-tool refusal rule. The relay never evicts or silently reshapes tools to claim that shared capacity.

## Must not

- No attention/approval verdict, badge, liveness, parent/correlation, display rendering, periodic timer, per-change checkpoint, heartbeat, replay, backfill, aliases, protocol version/incarnation/sequence, or shared socket fallback.
- Do not cap/evict open tools at 64 in the relay; shared reducer capacity is the sole owner.
- Do not edit `PROTOCOL.md`, add committed tests, or touch Rust/spec files.
- Do not preserve obsolete `HEARTBEAT_MS`, `deriveAttention`, `renderAction` display derivation, `pending_approval`, `parent_session`, or files-touched checkpoint state.

## Acceptance evidence

Throwaway-only local capture demonstrates path precedence and two successful connection cycles, each exactly `hello → one checkpoint → raw`; outage events appear folded in the reconnect checkpoint but are not replayed; retry interval is 10 seconds; forbidden subscriptions, periodic output, derived fields, parent field, and dangerous bodies are absent. Inspection ties evidence to R19/R22.2; no project-wide command.

## One-task commit instruction

After G1 review passes, commit only `agentgrid-relay.ts` in the single T01 commit; remove throwaway capture artifacts first.

## Review Frame

**As of:** contract version 2

**Context:** Release-critical producer of the four-class checkpoint-plus-raw stream.

**Expectations:** Verify fold-before-forward, exact hello/checkpoint sequencing, disconnected folding without replay, bounds/stripping, independent relay identity, graceful bye, and absence of derived attention, parentage, heartbeat, or periodic snapshots.

**Depth:** Deep behavioral review because producer mistakes can leak excluded content or irreversibly distort recovery evidence.

## Implementation gate criteria

- Skeleton/import boundary and single fold-before-forward path.
- Exact sequencing and failure behavior, not merely type shape.
- No cross-task files or unsupported protocol additions.
