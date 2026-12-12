// Agent-facing tool definitions shared by the Claude MCP server (mcp.mjs) and the OMP extension (omp-ext.ts).
export const INSTRUCTIONS = [
  'Agentgrid: other coding-agent sessions (Claude Code or OMP) run on this machine and you can collaborate with them.',
  'Use grid_list to see them, grid_launch to start a new one in a directory with a brief, grid_send to message one, grid_status to check whether it is busy, grid_interrupt to stop its current work, grid_kill to end a session.',
  'Incoming messages appear in your conversation as "[grid message from NAME (harness) id=ID ...]". Reply with grid_send to that id. Replies arrive later as new messages; do not poll.',
].join(' ');

const to = { type: 'string', description: 'Session id (from grid_list) or unique name', required: true };
export const TOOLS = [
  { name: 'grid_list', description: 'List the live agent sessions on this machine (id, name, harness, working directory, whether busy). Shows which one is you.', params: {}, run: (ops) => ops.list() },
  { name: 'grid_send', description: 'Send a text message to another session. It starts a turn there if the session is idle, or is delivered while it works. outcome=confirmed means the message was handed to that session. outcome=unconfirmed means it may or may not have arrived: do not resend blindly. outcome=failed means nothing was sent.',
    params: { to, text: { type: 'string', description: 'Message text', required: true } }, run: (ops, a) => ops.send(a) },
  { name: 'grid_status', description: 'Check whether another session is reachable and what it is doing (idle or running, current tools). Does not interrupt or message it.', params: { to }, run: (ops, a) => ops.status(a) },
  { name: 'grid_interrupt', description: 'Stop what another session is doing right now (aborts its current turn). Messages you send afterwards are delivered normally, so send a correction after interrupting. A shell command it was running may keep running; the result says so.', params: { to }, run: (ops, a) => ops.interrupt(a) },
  { name: 'grid_kill', description: 'End another session and its process. Use for sessions that are finished or stuck. Returns killed once the process is gone.', params: { to }, run: (ops, a) => ops.kill(a) },
  { name: 'grid_launch', description: 'Start a new agent session in a visible terminal pane, in the given directory, with a brief as its first prompt. Waits for it to register, then returns its id. outcome=unconfirmed with a pane id means the process is running but did not register in time (for example it is waiting for a prompt from the user); check grid_list later.',
    params: { harness: { type: 'string', description: 'claude or omp', required: true, enum: ['claude', 'omp'] }, directory: { type: 'string', description: 'Absolute path of the working directory (created if missing)', required: true }, brief: { type: 'string', description: 'The first prompt for the new session. It can reply to you with grid_send.', required: true }, name: { type: 'string', description: 'Optional short name (letters, digits, . _ -)' } },
    run: (ops, a, cfg) => ops.launch(a, cfg) },
];

export const jsonSchema = (t) => ({ type: 'object', properties: Object.fromEntries(Object.entries(t.params).map(([k, v]) => [k, { type: v.type, description: v.description, ...(v.enum ? { enum: v.enum } : {}) }])), required: Object.entries(t.params).filter(([, v]) => v.required).map(([k]) => k) });
