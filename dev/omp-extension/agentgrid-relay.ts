/**
 * agentgrid-relay — omp extension that streams execution events to agentgrid.
 *
 * Connects to a unix socket where agentgrid listens. Each line is a JSON
 * message (JSONL protocol documented in PROTOCOL.md).
 *
 * Install: drop in <project>/.omp/extensions/ or add to ~/.omp/agent/config.yml
 * Single-run: omp -e ./agentgrid-relay.ts
 */

import type { ExtensionAPI } from "@oh-my-pi/pi-coding-agent";

const SOCKET_PATH =
  process.env.AGENTGRID_OMP_SOCKET ?? "/tmp/agentgrid-omp.sock";

const HEARTBEAT_MS = 5_000;
const RECONNECT_MS = 10_000;
const MAX_RECENT_ACTIONS = 20;
const MAX_TEXT_CAPTURE = 500;

// Tools that modify files. Verified against omp v18.2.7 tool schemas.
// write: { path, content }
// edit:  { input } — line-anchored patch language, file path embedded in input text
// ast_edit: { ops, paths } — paths is an array of file/glob targets
const FILE_WRITE_TOOLS = new Set(["write", "edit", "ast_edit"]);

// Extract file paths from tool args. Returns all discovered paths.
function extractFilePaths(toolName: string, args: any): string[] {
  if (!args) return [];
  switch (toolName) {
    case "write":
      return args.path ? [args.path] : [];
    case "ast_edit":
      return Array.isArray(args.paths) ? args.paths : [];
    case "edit":
      // edit's input is a patch string; the first line is typically the file path.
      // Format: ":path/to/file\n..." — extract leading path reference.
      if (typeof args.input === "string") {
        const match = args.input.match(/^:?([^\n:]+\.\w+)/);
        return match ? [match[1].trim()] : [];
      }
      return [];
    default:
      return [];
  }
}

function truncate(text: string, max: number): string {
  if (text.length <= max) return text;
  return text.slice(0, max) + "...";
}

// Render a human-readable action label. Uses omp's intent field when available,
// otherwise falls back to tool-specific arg inspection.
// Verified tool schemas:
//   read:       { path }
//   bash:       { command, timeout?, cwd?, pty?, async? }
//   write:      { path, content }
//   edit:       { input }  — patch text, file embedded
//   ast_edit:   { ops, paths }
//   glob:       { path?, hidden?, gitignore?, limit? }
//   grep:       { pattern, path?, case?, gitignore?, skip? }
//   eval:       { language, code, title?, timeout?, reset? }
//   task:       { context, tasks[] }
//   hub:        { op, to?, message?, ... }
//   todo:       { op, task?, phase?, ... }
//   web_search: { query, recency?, limit?, ... }
//   debug:      { action, program?, file?, line?, ... }
//   goal:       { op, objective?, ... }
function renderAction(toolName: string, args: any, intent?: string): string {
  if (intent) return `${toolName}: ${truncate(intent, 60)}`;
  if (!args) return toolName;

  switch (toolName) {
    case "read":
    case "write":
      return args.path ? `${toolName}: ${args.path}` : toolName;
    case "bash":
      return args.command ? `bash: ${truncate(String(args.command), 60)}` : "bash";
    case "edit":
      if (typeof args.input === "string") {
        const match = args.input.match(/^:?([^\n:]+\.\w+)/);
        return match ? `edit: ${match[1].trim()}` : "edit";
      }
      return "edit";
    case "ast_edit":
      return Array.isArray(args.paths) ? `ast_edit: ${args.paths.join(", ")}` : "ast_edit";
    case "grep":
      return args.pattern ? `grep: ${truncate(args.pattern, 40)}` : "grep";
    case "glob":
      return args.path ? `glob: ${args.path}` : "glob: .";
    case "eval":
      return args.title ? `eval: ${args.title}` : `eval: ${args.language ?? "?"}`;
    case "web_search":
      return args.query ? `web_search: ${truncate(args.query, 50)}` : "web_search";
    case "task":
      return Array.isArray(args.tasks)
        ? `task: ${args.tasks.length} subagent(s)`
        : "task";
    case "hub":
      return args.op ? `hub: ${args.op}${args.to ? ` → ${args.to}` : ""}` : "hub";
    case "todo":
      return args.op ? `todo: ${args.op}` : "todo";
    case "debug":
      return args.action ? `debug: ${args.action}` : "debug";
    case "goal":
      return args.op ? `goal: ${args.op}` : "goal";
    default: {
      const path = args.path ?? args.file;
      const cmd = args.command ?? args.cmd;
      if (path) return `${toolName}: ${path}`;
      if (cmd) return `${toolName}: ${truncate(String(cmd), 60)}`;
      return toolName;
    }
  }
}

// Extract plain text from an omp message content array.
// Content is [{type:"text", text:"..."}, {type:"thinking", ...}, ...].
function extractText(content: any[]): string {
  if (!Array.isArray(content)) return "";
  return content
    .filter((b: any) => b.type === "text" && b.text)
    .map((b: any) => b.text)
    .join("");
}

// --- Session state ---

interface ActiveTool {
  tool_call_id: string;
  tool_name: string;
  started_at: number;
  action_label: string;
}

interface SessionState {
  session_id: string;
  cwd: string;
  model: string;
  wire_title: string;
  parent_session: string | null;
  created_at: number;

  turn_active: boolean;
  turn_started_at: number | null;
  pending_approval: string | null;

  current_tool: string | null;
  active_tools: Map<string, ActiveTool>;
  recent_actions: string[];
  files_touched: Set<string>;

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
    parent_session: null,
    created_at: Date.now(),
    turn_active: false,
    turn_started_at: null,
    pending_approval: null,
    current_tool: null,
    active_tools: new Map(),
    recent_actions: [],
    files_touched: new Set(),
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

// --- Socket ---

class RelaySocket {
  private socket: any = null;
  private connecting = false;
  private closed = false;

  async connect(): Promise<boolean> {
    if (this.closed || this.connecting) return false;
    if (this.socket) return true;
    this.connecting = true;
    try {
      this.socket = await Bun.connect({
        unix: SOCKET_PATH,
        socket: {
          data: () => {},
          close: () => { this.socket = null; },
          error: () => { this.socket = null; },
          connectError: () => { this.socket = null; },
        },
      });
      return true;
    } catch {
      this.socket = null;
      return false;
    } finally {
      this.connecting = false;
    }
  }

  write(msg: Record<string, unknown>): void {
    if (!this.socket) return;
    try {
      this.socket.write(JSON.stringify(msg) + "\n");
    } catch {
      this.socket = null;
    }
  }

  end(): void {
    this.closed = true;
    try { this.socket?.end(); } catch {}
    this.socket = null;
  }

  get connected(): boolean { return this.socket !== null; }
}

// --- Extension ---

export default function agentgridRelay(pi: ExtensionAPI) {
  const relay = new RelaySocket();
  const state = freshState();
  let heartbeatTimer: ReturnType<typeof setInterval> | null = null;
  let reconnectTimer: ReturnType<typeof setInterval> | null = null;

  function emit(msg: Record<string, unknown>): void {
    relay.write(msg);
  }

  function deriveAttention(): {
    state: "running" | "idle" | "needs_you";
    kind?: "permission";
  } {
    if (state.pending_approval) return { state: "needs_you", kind: "permission" };
    if (state.turn_active) return { state: "running" };
    return { state: "idle" };
  }

  function snapshot(): void {
    const attention = deriveAttention();
    const freshestToolStart = state.active_tools.size > 0
      ? Math.max(...[...state.active_tools.values()].map((t) => t.started_at))
      : null;

    emit({
      type: "snapshot",
      session_id: state.session_id,
      cwd: state.cwd,
      model: state.model,
      wire_title: state.wire_title || null,
      parent_session: state.parent_session,
      created_at: state.created_at,

      attention: attention.state,
      attention_detail: {
        state: attention.state,
        kind: attention.kind ?? null,
        turn_started: state.turn_started_at,
        tool_active_since: freshestToolStart,
      },

      current_action: state.current_tool
        ? [...state.active_tools.values()].at(-1)?.action_label ?? state.current_tool
        : null,
      active_tools: [...state.active_tools.values()].map((t) => ({
        tool_call_id: t.tool_call_id,
        tool_name: t.tool_name,
        started_at: t.started_at,
        action_label: t.action_label,
      })),
      recent_actions: state.recent_actions.slice(),
      files_touched: [...state.files_touched],

      usage: { ...state.usage },
      final_assistant_text: state.final_assistant_text || null,
      last_user_prompt: state.last_user_prompt || null,

      timestamp: Date.now(),
    });
  }

  function pushRecentAction(label: string): void {
    state.recent_actions.push(label);
    if (state.recent_actions.length > MAX_RECENT_ACTIONS) {
      state.recent_actions.shift();
    }
  }

  function startTimers(): void {
    heartbeatTimer = setInterval(() => {
      if (relay.connected) snapshot();
    }, HEARTBEAT_MS);
    reconnectTimer = setInterval(async () => {
      if (!relay.connected) {
        const ok = await relay.connect();
        if (ok && state.session_id) {
          emit({
            type: "session_hello",
            session_id: state.session_id,
            cwd: state.cwd,
            model: state.model,
            wire_title: state.wire_title || null,
            parent_session: state.parent_session,
            created_at: state.created_at,
            timestamp: Date.now(),
          });
          snapshot();
        }
      }
    }, RECONNECT_MS);
  }

  function stopTimers(): void {
    if (heartbeatTimer) clearInterval(heartbeatTimer);
    if (reconnectTimer) clearInterval(reconnectTimer);
  }

  // Try to read session name from the runtime API.
  function refreshTitle(): void {
    try {
      const rt = (pi as any).runtime;
      const name = rt?.getSessionName?.() ?? rt?.sessionName;
      if (name) state.wire_title = String(name);
    } catch {}
  }

  // ========== Event handlers ==========

  // -- Session --
  // session_start payload: { type: "session_start" } — no fields.
  // cwd is available as pi.cwd.

  pi.on("session_start", async (_event: any) => {
    state.session_id = crypto.randomUUID();
    state.cwd = (pi as any).cwd ?? process.cwd();
    state.created_at = Date.now();

    await relay.connect();

    emit({
      type: "session_hello",
      session_id: state.session_id,
      cwd: state.cwd,
      model: state.model,
      wire_title: state.wire_title || null,
      parent_session: state.parent_session,
      created_at: state.created_at,
      timestamp: Date.now(),
    });
    snapshot();
    startTimers();
  });

  pi.on("session_shutdown", () => {
    emit({
      type: "session_bye",
      session_id: state.session_id,
      timestamp: Date.now(),
    });
    stopTimers();
    relay.end();
  });

  // -- Agent --
  // before_agent_start: { type, prompt, images, systemPrompt }
  // Captures the user's prompt for print mode where input event doesn't fire.

  pi.on("before_agent_start", (event: any) => {
    if (event.prompt && !state.last_user_prompt) {
      state.last_user_prompt = truncate(String(event.prompt), MAX_TEXT_CAPTURE);
    }
  });

  pi.on("agent_start", (event: any) => {
    emit({
      type: "agent_start",
      session_id: state.session_id,
      agent_id: event.agentId ?? event.id ?? null,
      parent_session: event.parentSession ?? null,
      timestamp: Date.now(),
    });
  });

  pi.on("agent_end", (event: any) => {
    emit({
      type: "agent_end",
      session_id: state.session_id,
      agent_id: event.agentId ?? event.id ?? null,
      timestamp: Date.now(),
    });
  });

  // -- Turns --
  // turn_start: { type, turnIndex, timestamp }
  // turn_end: { type, turnIndex, message, toolResults }

  pi.on("turn_start", (event: any) => {
    state.turn_active = true;
    state.turn_started_at = event.timestamp ?? Date.now();
    emit({
      type: "turn_start",
      session_id: state.session_id,
      turn_index: event.turnIndex ?? null,
      timestamp: Date.now(),
    });
    snapshot();
  });

  pi.on("turn_end", (event: any) => {
    state.turn_active = false;
    state.active_tools.clear();
    state.current_tool = null;
    state.pending_approval = null;

    // turn_end carries the final assistant message — extract text and usage.
    const msg = event.message;
    if (msg) {
      if (msg.model) state.model = String(msg.model);
      const text = extractText(msg.content);
      if (text) {
        state.final_assistant_text = truncate(text, MAX_TEXT_CAPTURE);
      }
    }

    emit({
      type: "turn_end",
      session_id: state.session_id,
      turn_index: event.turnIndex ?? null,
      timestamp: Date.now(),
    });
    snapshot();
  });

  // -- Messages --
  // message_start/end: { type, message: { role, content: [...], model?, usage?, provider?, api? } }
  // message_update: { type, message: { role, content: [...], model?, usage? }, assistantMessageEvent }
  //
  // content is an array of blocks: { type: "text", text: "..." } or { type: "thinking", thinking: "..." }
  // model and usage appear on assistant messages.
  // usage shape: { input, output, cacheRead, cacheWrite, totalTokens, cost: { input, output, ... } }

  pi.on("message_start", (event: any) => {
    const msg = event.message;
    const role = msg?.role ?? "unknown";

    // Capture user prompt.
    if (role === "user") {
      const text = extractText(msg.content);
      if (text) {
        state.last_user_prompt = truncate(text, MAX_TEXT_CAPTURE);
      }
    }

    // Capture model from assistant messages.
    if (role === "assistant" && msg.model) {
      state.model = String(msg.model);
    }

    emit({
      type: "message_start",
      session_id: state.session_id,
      role,
      timestamp: Date.now(),
    });
  });

  pi.on("message_end", (event: any) => {
    const msg = event.message;
    const role = msg?.role ?? "unknown";

    if (role === "assistant") {
      // Capture model.
      if (msg.model) state.model = String(msg.model);

      // Capture final text.
      const text = extractText(msg.content);
      if (text) {
        state.final_assistant_text = truncate(text, MAX_TEXT_CAPTURE);
      }

      // Accumulate usage from this response.
      const u = msg.usage;
      if (u) {
        state.usage.input_tokens += u.input ?? 0;
        state.usage.output_tokens += u.output ?? 0;
        state.usage.cache_read_tokens += u.cacheRead ?? 0;
        state.usage.cache_creation_tokens += u.cacheWrite ?? 0;
        state.usage.total_tokens += u.totalTokens ?? 0;
      }
    }

    emit({
      type: "message_end",
      session_id: state.session_id,
      role,
      model: state.model || null,
      timestamp: Date.now(),
    });
  });

  // message_update carries accumulated text (not deltas).
  // We don't relay these — too noisy. Text is captured at message_end.

  // -- User input (interactive mode) --

  pi.on("input", (event: any) => {
    const text = event.text ?? event.content ?? event.message ?? "";
    if (text) {
      state.last_user_prompt = truncate(String(text), MAX_TEXT_CAPTURE);
    }
    emit({
      type: "user_input",
      session_id: state.session_id,
      text: state.last_user_prompt,
      timestamp: Date.now(),
    });
    snapshot();
  });

  // -- Tool lifecycle --
  // tool_call: { type, toolName, toolCallId, input }
  // tool_execution_start: { type, toolCallId, toolName, args, intent }
  // tool_execution_end: { type, toolCallId, toolName, result, isError }
  // tool_result: { type, toolName, toolCallId, input, content, details, isError }

  pi.on("tool_call", (event: any) => {
    const name = event.toolName ?? "unknown";
    const args = event.input ?? {};
    for (const p of extractFilePaths(name, args)) state.files_touched.add(p);
  });

  pi.on("tool_execution_start", (event: any) => {
    const id = event.toolCallId;
    const name = event.toolName ?? "unknown";
    const args = event.args ?? {};
    const intent = event.intent;
    const label = renderAction(name, args, intent);

    state.active_tools.set(id, {
      tool_call_id: id,
      tool_name: name,
      started_at: Date.now(),
      action_label: label,
    });
    state.current_tool = name;
    pushRecentAction(label);

    for (const p of extractFilePaths(name, args)) state.files_touched.add(p);

    emit({
      type: "tool_start",
      session_id: state.session_id,
      tool_call_id: id,
      tool_name: name,
      action_label: label,
      intent: intent ?? null,
      timestamp: Date.now(),
    });
    snapshot();
  });

  pi.on("tool_execution_end", (event: any) => {
    const id = event.toolCallId;
    const info = state.active_tools.get(id);
    state.active_tools.delete(id);

    const remaining = [...state.active_tools.values()];
    state.current_tool =
      remaining.length > 0 ? remaining[remaining.length - 1].tool_name : null;

    emit({
      type: "tool_end",
      session_id: state.session_id,
      tool_call_id: id,
      tool_name: info?.tool_name ?? event.toolName ?? "unknown",
      action_label: info?.action_label ?? null,
      duration_ms: info ? Date.now() - info.started_at : 0,
      is_error: event.isError ?? false,
      timestamp: Date.now(),
    });
    snapshot();
  });

  // -- Approval --
  // tool_approval_requested / tool_approval_resolved — may not fire in
  // --auto-approve mode. Verified event names, payload shape TBD.

  pi.on("tool_approval_requested", (event: any) => {
    const name = event.toolName ?? event.name ?? "unknown";
    state.pending_approval = name;
    emit({
      type: "approval_requested",
      session_id: state.session_id,
      tool_call_id: event.toolCallId ?? null,
      tool_name: name,
      timestamp: Date.now(),
    });
    snapshot();
  });

  pi.on("tool_approval_resolved", (event: any) => {
    state.pending_approval = null;
    emit({
      type: "approval_resolved",
      session_id: state.session_id,
      tool_call_id: event.toolCallId ?? null,
      tool_name: event.toolName ?? "unknown",
      approved: event.approved ?? true,
      timestamp: Date.now(),
    });
    snapshot();
  });

  // -- Provider request (model discovery fallback) --
  // before_provider_request: { type, payload: { model, ... } }
  // No after_provider_response event exists — usage comes from message events.

  pi.on("before_provider_request", (event: any) => {
    const model = event.payload?.model;
    if (model && !state.model) {
      state.model = String(model);
    }
  });
}
