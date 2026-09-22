/**
 * agentgrid-relay — omp extension that streams execution events to agentgrid.
 *
 * One invocation owns one fold and one relay socket. On every successful
 * (re)connect it writes `session_hello` and then exactly one neutral `snapshot`
 * checkpoint, and after that forwards bounded native omp raw event lines as
 * they are observed. The fold keeps running while the socket is down; a 10 s
 * retry re-announces with a fresh checkpoint. Nothing is queued, replayed, or
 * backfilled, and the relay derives no attention, liveness, parentage, or
 * display state (docs/specs/dashboard/omp.md R19, R22.2-R24.1).
 *
 * Install: drop in <project>/.omp/extensions/ or add to ~/.omp/agent/config.yml
 * Single-run: omp -e ./agentgrid-relay.ts
 */

import type { ExtensionAPI } from "@oh-my-pi/pi-coding-agent";

const RECONNECT_MS = 10_000;
const MAX_RECENT_ACTIONS = 16;
const MAX_TEXT_CAPTURE = 500;
/** Per-string cap for a copied raw subfield. */
const MAX_RAW_STRING = 2_048;
/** Whole-line budget for copied raw subfields; the transport bound is 64 KiB. */
const MAX_RAW_BUDGET = 16 * 1024;
const MAX_RAW_DEPTH = 4;
const MAX_RAW_ARRAY = 64;

/**
 * Native omp event names the relay subscribes to and forwards (R19/R22). This
 * table is the single source of truth for both subscription and stripping, so a
 * kind can never be forwarded without being allowlisted here. `message_update`
 * and `tool_execution_update` are deliberately absent: no per-token or
 * per-progress line is ever subscribed to or emitted (R22.2).
 */
const FORWARDED_KINDS: Record<string, true> = {
  turn_start: true,
  turn_end: true,
  message_start: true,
  message_end: true,
  before_agent_start: true,
  input: true,
  tool_call: true,
  tool_execution_start: true,
  tool_execution_end: true,
  before_provider_request: true,
  tool_approval_requested: true,
  tool_approval_resolved: true,
  agent_start: true,
  agent_end: true,
};

/**
 * Subfields removed from a copied raw event: provider/tool bodies, system
 * prompts, images, thinking blocks, and cost figures never leave the extension.
 * Everything else is forwarded verbatim under its native name.
 */
const STRIPPED_FIELDS: Record<string, true> = {
  payload: true,
  result: true,
  toolResults: true,
  systemPrompt: true,
  images: true,
  thinking: true,
  cost: true,
};

/** Signatures are never copied under any native spelling (R19/R22.2). */
function isStrippedField(key: string): boolean {
  return STRIPPED_FIELDS[key] === true || key.endsWith("signature") || key.endsWith("Signature");
}

/** The socket surface the relay uses; a Bun connect result satisfies it. */
interface RelayConnection {
  write(data: string): void;
  end(): void;
}

/** Minimal slice of `ExtensionAPI` the relay reads beyond event subscription. */
interface ExtensionEnv {
  cwd?: unknown;
  runtime?: { getSessionName?: () => unknown; sessionName?: unknown };
}

/** User-scoped socket resolution; `null` means omp monitoring is off (R19/R24). */
function ompSocketPath(env: NodeJS.ProcessEnv): string | null {
  const override = env.AGENTGRID_OMP_SOCKET;
  if (override) return override;
  const runtime = env.XDG_RUNTIME_DIR;
  if (runtime) return `${runtime}/dashboard-omp.sock`;
  const home = env.HOME;
  if (home) return `${home}/.local/state/dashboard/omp.sock`;
  return null;
}

function truncate(text: string, max: number): string {
  if (text.length <= max) return text;
  return text.slice(0, Math.max(0, max - 3)) + "...";
}

/** Plain text of an omp message content array; thinking/other blocks ignored. */
function extractText(content: unknown[]): string {
  if (!Array.isArray(content)) return "";
  let text = "";
  for (const block of content) {
    if (block && typeof block === "object" && (block as { type?: unknown }).type === "text") {
      const part = (block as { text?: unknown }).text;
      if (typeof part === "string") text += part;
    }
  }
  return text;
}

/** Event-local fact time: the native timestamp when present, else observation time. */
function factTime(event: Record<string, unknown>): number {
  const native = event.timestamp;
  return typeof native === "number" && Number.isFinite(native) ? native : Date.now();
}

/**
 * Bound one copied raw value: strings capped, arrays and object depth capped,
 * excluded subfields dropped. Oversized bodies are stripped before
 * serialization so a single raw line cannot exceed the transport bound.
 */
function boundValue(value: unknown, depth: number): unknown {
  if (value === undefined) return undefined;
  if (typeof value === "string") return truncate(value, MAX_RAW_STRING);
  if (value === null || typeof value === "number" || typeof value === "boolean") return value;
  if (Array.isArray(value)) {
    if (depth >= MAX_RAW_DEPTH) return [];
    return value.slice(0, MAX_RAW_ARRAY).map((item) => boundValue(item, depth + 1));
  }
  if (typeof value !== "object") return null;
  if (depth >= MAX_RAW_DEPTH) return {};

  const out: Record<string, unknown> = {};
  const role = (value as { role?: unknown }).role;
  for (const [key, nested] of Object.entries(value as Record<string, unknown>)) {
    if (isStrippedField(key)) continue;
    // Message content is reduced to its text blocks: thinking, signature, and
    // image blocks never leave the extension (R22.2). A toolResult message
    // carries a tool output body, so no content of it is forwarded at all —
    // there is no tool_result body stream (R22/R22.2).
    if (key === "content" && Array.isArray(nested)) {
      if (role === "toolResult") continue;
      out.content = nested
        .filter((block) => !!block && typeof block === "object" && (block as { type?: unknown }).type === "text")
        .slice(0, MAX_RAW_ARRAY)
        .map((block) => boundValue(block, depth + 1));
      continue;
    }
    const bounded = boundValue(nested, depth + 1);
    if (bounded !== undefined) out[key] = bounded;
  }
  return out;
}

/** Copy one observed event as a native-named raw line, or `null` if it is not forwardable. */
function stripRawEvent(kind: string, event: unknown): Record<string, unknown> | null {
  if (!FORWARDED_KINDS[kind]) return null;

  const out: Record<string, unknown> = { type: kind };
  if (!event || typeof event !== "object") return out;
  const source = event as Record<string, unknown>;

  // A provider request is forwarded for its model fact only — the request body
  // (messages, system prompt, tools) never crosses the socket.
  if (kind === "before_provider_request") {
    const payload = source.payload as { model?: unknown } | undefined;
    const model = payload?.model ?? source.model;
    if (typeof model === "string" && model) out.model = truncate(model, MAX_RAW_STRING);
    return out;
  }

  let budget = MAX_RAW_BUDGET;
  for (const [key, value] of Object.entries(source)) {
    if (key === "type" || key === "session_id" || key === "timestamp") continue;
    if (isStrippedField(key)) continue;
    const bounded = boundValue(value, 0);
    if (bounded === undefined) continue;
    const size = JSON.stringify(bounded)?.length ?? 0;
    if (size > budget) continue;
    budget -= size;
    out[key] = bounded;
  }
  return out;
}

/** Neutral open-tool fact: omp's intent, else a bounded args fact, never a rendered line. */
function actionOrArgsFact(name: string, args: unknown, intent: unknown): string {
  if (typeof intent === "string" && intent.trim()) return truncate(intent.trim(), MAX_TEXT_CAPTURE);
  if (args !== undefined && args !== null) {
    try {
      const encoded = JSON.stringify(args);
      if (encoded && encoded !== "{}") return truncate(encoded, MAX_TEXT_CAPTURE);
    } catch {
      // Nothing is invented when args cannot be serialized (R22).
    }
  }
  return name;
}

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
  usage: {
    input_tokens: number;
    output_tokens: number;
    cache_read_tokens: number;
    cache_creation_tokens: number;
    total_tokens: number;
  };
}

function freshState(): SessionState {
  return {
    session_id: "",
    cwd: "",
    model: "",
    wire_title: "",
    created_at: Date.now(),
    turn_active: false,
    turn_started_at: null,
    active_tools: new Map(),
    recent_actions: [],
    final_assistant_text: "",
    last_user_prompt: "",
    usage: {
      input_tokens: 0,
      output_tokens: 0,
      cache_read_tokens: 0,
      cache_creation_tokens: 0,
      total_tokens: 0,
    },
  };
}

/** One neutral current-state checkpoint (R19): no attention, liveness, parent, files, or bodies. */
function checkpoint(state: SessionState): Record<string, unknown> {
  const openTools = [...state.active_tools.values()].map((tool) => ({
    tool_call_id: tool.tool_call_id,
    name: tool.name,
    action_or_args_fact: tool.action_or_args_fact,
    started_fact: tool.started_fact,
  }));

  return {
    type: "snapshot",
    session_id: state.session_id,
    cwd: state.cwd,
    created_at: state.created_at,
    turn_open: state.turn_active,
    turn_started_fact: state.turn_active ? state.turn_started_at : null,
    open_tools: openTools,
    recent_actions: state.recent_actions.slice(),
    usage_totals: {
      input_tokens: state.usage.input_tokens,
      output_tokens: state.usage.output_tokens,
      cache_read_tokens: state.usage.cache_read_tokens,
      cache_creation_tokens: state.usage.cache_creation_tokens,
      total_tokens: state.usage.total_tokens,
    },
    last_prompt: state.last_user_prompt || null,
    final_text: state.final_assistant_text || null,
    model: state.model || null,
    title: state.wire_title || null,
    timestamp: Date.now(),
  };
}

function pushRecentAction(state: SessionState, fact: string): void {
  state.recent_actions.push(fact);
  while (state.recent_actions.length > MAX_RECENT_ACTIONS) state.recent_actions.shift();
}

/**
 * Update the fold for one accepted event, before it is forwarded. Folding runs
 * identically whether or not the socket is connected (R21/R24.1).
 */
function foldEvent(state: SessionState, kind: string, event: unknown): void {
  const payload = (event && typeof event === "object" ? event : {}) as Record<string, unknown>;

  switch (kind) {
    case "turn_start":
      state.turn_active = true;
      state.turn_started_at = factTime(payload);
      break;

    case "turn_end": {
      state.turn_active = false;
      state.turn_started_at = null;
      state.active_tools.clear();
      const message = payload.message as { model?: unknown; content?: unknown[] } | undefined;
      if (message) {
        if (message.model) state.model = String(message.model);
        const text = extractText(message.content ?? []);
        if (text) state.final_assistant_text = truncate(text, MAX_TEXT_CAPTURE);
      }
      break;
    }

    case "message_start": {
      const message = payload.message as { role?: unknown; content?: unknown[]; model?: unknown } | undefined;
      if (!message) break;
      if (message.role === "user") {
        const text = extractText(message.content ?? []);
        if (text) state.last_user_prompt = truncate(text, MAX_TEXT_CAPTURE);
      } else if (message.role === "assistant" && message.model) {
        state.model = String(message.model);
      }
      break;
    }

    case "message_end": {
      const message = payload.message as
        | { role?: unknown; content?: unknown[]; model?: unknown; usage?: Record<string, unknown> }
        | undefined;
      if (!message || message.role !== "assistant") break;
      if (message.model) state.model = String(message.model);
      const text = extractText(message.content ?? []);
      if (text) state.final_assistant_text = truncate(text, MAX_TEXT_CAPTURE);
      const usage = message.usage;
      if (usage) {
        state.usage.input_tokens += Number(usage.input ?? 0) || 0;
        state.usage.output_tokens += Number(usage.output ?? 0) || 0;
        state.usage.cache_read_tokens += Number(usage.cacheRead ?? 0) || 0;
        state.usage.cache_creation_tokens += Number(usage.cacheWrite ?? 0) || 0;
        state.usage.total_tokens += Number(usage.totalTokens ?? 0) || 0;
      }
      break;
    }

    case "before_agent_start":
      // omp's prompt fact always refreshes the folded last prompt; a guard here
      // would leave a reconnect checkpoint reporting a stale prompt (R19/R22).
      if (typeof payload.prompt === "string" && payload.prompt) {
        state.last_user_prompt = truncate(payload.prompt, MAX_TEXT_CAPTURE);
      }
      break;

    case "input": {
      const text = payload.text ?? payload.content ?? payload.message ?? "";
      if (text) state.last_user_prompt = truncate(String(text), MAX_TEXT_CAPTURE);
      break;
    }

    case "tool_execution_start": {
      const id = payload.toolCallId ? String(payload.toolCallId) : "";
      if (!id) break;
      const name = String(payload.toolName ?? "unknown");
      const fact = actionOrArgsFact(name, payload.args, payload.intent);
      state.active_tools.set(id, {
        tool_call_id: id,
        name,
        action_or_args_fact: fact,
        started_fact: factTime(payload),
      });
      pushRecentAction(state, fact);
      break;
    }

    case "tool_execution_end": {
      const id = payload.toolCallId ? String(payload.toolCallId) : "";
      if (id) state.active_tools.delete(id);
      break;
    }

    case "before_provider_request":
      if (!state.model) {
        const model = (payload.payload as { model?: unknown } | undefined)?.model;
        if (model) state.model = String(model);
      }
      break;

    default:
      // message_start/end are handled above; tool_call, approvals, and agent
      // records contribute no folded fact and are forwarded unmodified.
      break;
  }
}

class RelaySocket {
  private socket: RelayConnection | null = null;
  private connecting = false;
  private closed = false;

  constructor(private readonly path: string) {}

  async connect(): Promise<boolean> {
    if (this.closed || this.connecting) return false;
    if (this.socket) return true;
    this.connecting = true;
    try {
      // Bun's socket type is unavailable here (no installed types) and its
      // write signature is a superset of the one the relay uses.
      this.socket = (await Bun.connect({
        unix: this.path,
        socket: {
          data: () => {},
          close: () => { this.socket = null; },
          error: () => { this.socket = null; },
          connectError: () => { this.socket = null; },
        },
      })) as unknown as RelayConnection;
      return true;
    } catch {
      // R23: a transport failure is swallowed by relay mechanics and never
      // reaches omp; the fold keeps running and the retry loop re-announces.
      this.socket = null;
      return false;
    } finally {
      this.connecting = false;
    }
  }

  /** Writes one JSONL line; a failed write marks the socket disconnected (nothing is queued). */
  write(msg: Record<string, unknown>): boolean {
    if (!this.socket) return false;
    try {
      this.socket.write(JSON.stringify(msg) + "\n");
      return true;
    } catch {
      // R23: a failed write marks the socket disconnected; no line is queued
      // and nothing is replayed, and omp is never affected.
      this.socket = null;
      return false;
    }
  }

  end(): void {
    this.closed = true;
    try { this.socket?.end(); } catch {}
    // Shutdown remains a no-op if the socket already failed (R23).
    this.socket = null;
  }

  get connected(): boolean { return this.socket !== null; }
}

export default function agentgridRelay(pi: ExtensionAPI): void {
  const socketPath = ompSocketPath(process.env);
  if (!socketPath) return; // no user-scoped location: monitoring is off, never an error (R19/R24)

  const relay = new RelaySocket(socketPath);
  const state = freshState();
  state.session_id = crypto.randomUUID();

  let started = false;
  const reconnectTimer = setInterval(() => {
    if (started && !relay.connected) void announce();
  }, RECONNECT_MS);

  // The extension API is only partly typed here; naming the slice keeps reads checked.
  const env = pi as unknown as ExtensionEnv;
  const hooks = pi as unknown as { on: (name: string, handler: (event: unknown) => void) => void };

  function syncTitle(): void {
    try {
      const runtime = env.runtime;
      const name = runtime?.getSessionName?.() ?? runtime?.sessionName;
      if (typeof name === "string" && name) state.wire_title = name;
    } catch {
      // The runtime API is optional; an absent title stays null, never guessed (R19).
    }
  }

  /** On a fresh connection: hello, then exactly one checkpoint, synchronously. */
  async function announce(): Promise<void> {
    if (relay.connected) return;
    syncTitle();
    if (!(await relay.connect())) return;
    relay.write({
      type: "session_hello",
      session_id: state.session_id,
      cwd: state.cwd,
      model: state.model,
      wire_title: state.wire_title || null,
      created_at: state.created_at,
      timestamp: Date.now(),
    });
    relay.write(checkpoint(state));
  }

  /** Fold first, strip forbidden bodies, then forward one native-named raw line. */
  function accept(kind: string, event: unknown): void {
    foldEvent(state, kind, event);
    const raw = stripRawEvent(kind, event);
    if (!raw) return;
    raw.session_id = state.session_id;
    raw.timestamp = Date.now();
    relay.write(raw);
  }

  pi.on("session_start", async () => {
    state.cwd = String(env.cwd ?? process.cwd());
    started = true;
    await announce();
  });

  pi.on("session_shutdown", () => {
    clearInterval(reconnectTimer);
    relay.write({ type: "session_bye", session_id: state.session_id, timestamp: Date.now() });
    relay.end();
  });

  for (const kind of Object.keys(FORWARDED_KINDS)) {
    hooks.on(kind, (event: unknown) => accept(kind, event));
  }
}
