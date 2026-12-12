// Walking-skeleton OMP adapter: spawns the inbox stand-in, delivers with pi.sendMessage, acks on the child's stdin.
import fs from 'node:fs';
import { spawn } from 'node:child_process';
import readline from 'node:readline';
import { TOOLS, INSTRUCTIONS } from './tools.mjs';

const LOG = process.env.E2E_OMP_LOG!;
const nonce = Math.random().toString(36).slice(2, 6);
const log = (kind: string, d: any = {}) => { try { fs.appendFileSync(LOG, JSON.stringify({ time: new Date().toISOString(), src: 'omp-adapter', nonce, kind, ...d }) + '\n'); } catch {} };

export default function (pi: any) {
  let context: any, child: any, nativeId = '', shuttingDown = false;
  const spawns: number[] = [];
  const active = new Map<string, string>();
  const obs = () => ({
    at: Date.now(),
    main: context ? (context.isIdle() ? 'idle' : 'running') : 'unknown',
    tools: [...active.entries()].map(([id, name]) => ({ id, name, state: 'running' })),
    children: [],
    waiting: 'unknown',
  });
  const mode = () => { try { return fs.readFileSync(process.env.E2E_OMP_MODE_FILE!, 'utf8').trim() || 'auto'; } catch { return 'auto'; } };

  function startChild(why: string) {
    const now = Date.now();
    while (spawns.length && now - spawns[0] > 60000) spawns.shift();
    if (spawns.length >= 4) { log('inbox.inert', { reason: 'restart budget exhausted' }); return; }
    spawns.push(now);
    const argv = [process.env.E2E_INBOX!, '--harness', 'omp', '--grid-dir', process.env.E2E_GRID_DIR!, '--name', process.env.E2E_NAME ?? 'omp', '--log', process.env.E2E_EVIDENCE!];
    if (process.env.AGENTGRID_LAUNCH_TOKEN) argv.push('--launch-token', process.env.AGENTGRID_LAUNCH_TOKEN);
    const c = spawn(process.env.E2E_NODE!, argv, { env: { PATH: '/usr/bin:/bin', HOME: process.env.HOME! }, stdio: ['pipe', 'pipe', 'pipe'] });
    child = c;
    log('inbox.spawn', { why, pid: c.pid, n: spawns.length });
    const up = (o: any) => { if (c.stdin.writable) c.stdin.write(JSON.stringify(o) + '\n'); };
    c.stdin.on('error', (e: any) => log('inbox.stdin-error', { code: e.code }));
    c.stderr.on('data', (d: any) => log('inbox.stderr', { text: String(d).slice(0, 200) }));
    readline.createInterface({ input: c.stdout }).on('line', (line) => {
      let m: any;
      try { m = JSON.parse(line); } catch { log('inbox.bad-line', { line: line.slice(0, 120) }); return; }
      try { handle(m, up); } catch (e) { log('handle.error', { t: m.t, error: String(e) }); }
    });
    c.on('exit', (code, sig) => {
      log('inbox.exit', { pid: c.pid, code, sig });
      if (child === c) child = null;
      if (!shuttingDown) setTimeout(() => startChild('restart'), 1000);
    });
  }

  function handle(m: any, up: (o: any) => void) {
    if (m.t === 'hello') { log('inbox.hello', { id: m.id }); sendIdentity(up); return; }
    if (m.t === 'deliver') {
      const t0 = Date.now();
      const o = obs();
      const m_ = mode(); // auto | followup (G: deliverAs followUp)
      const opts = m_ === 'followup' ? { deliverAs: 'followUp', triggerTurn: true } : { triggerTurn: true };
      try {
        pi.sendMessage({ customType: 'grid-message', content: m.rendered, display: true, attribution: 'agent' }, opts);
      } catch (e) { log('send.threw', { msg_id: m.msg_id, error: String(e) }); up({ t: 'refuse', msg_id: m.msg_id, reason: 'sendMessage-failed' }); return; }
      log('deliver', { msg_id: m.msg_id, opts, mode: m_, main_at_deliver: o.main, tools: o.tools.map((t) => t.name) });
      up({ t: 'ack', msg_id: m.msg_id, observation: o });
      log('ack.sent', { msg_id: m.msg_id, ms: Date.now() - t0 });
    } else if (m.t === 'status') {
      up({ t: 'observation', req_id: m.req_id, observation: obs() });
    } else if (m.t === 'interrupt') {
      const before = obs();
      if (before.main === 'idle') { up({ t: 'interrupt-result', req_id: m.req_id, verdict: 'completed', note: 'nothing-running', main: 'idle', tools: [], children: [], queued_before: 0 }); return; }
      try {
        context.abort();
        log('abort.called', {});
        up({ t: 'interrupt-result', req_id: m.req_id, verdict: 'completed', main: 'idle', tools: before.tools.map((t) => ({ ...t, state: 'aborted' })), children: [], queued_before: context.hasPendingMessages?.() ? 1 : 0 });
      } catch (e) { up({ t: 'interrupt-result', req_id: m.req_id, verdict: 'failed', reason: String(e).slice(0, 120) }); }
    }
  }
  function sendIdentity(up?: (o: any) => void) {
    if (!context || !child) return;
    const id = context.sessionManager.getSessionId();
    if (id === nativeId) return;
    log('identity.changed', { from: nativeId, to: id });
    nativeId = id;
    if (child.stdin.writable) child.stdin.write(JSON.stringify({ t: 'identity', native_id: id, cwd: context.cwd }) + '\n');
  }

  // ---- agent tools (same names and behavior as the Claude MCP server); caller = this process
  let lib: any;
  const getLib = async () => lib ??= { ops: await import(process.env.E2E_OPS!), cfg: await import(process.env.E2E_LAUNCHCFG!) };
  for (const def of TOOLS as any[]) {
    const name = def.name;
    const shape: any = {};
    for (const [k, v] of Object.entries(def.params) as any) shape[k] = v.required ? pi.zod.string().describe(v.description) : pi.zod.string().optional().describe(v.description);
    pi.registerTool({
      name, label: name, description: def.description, parameters: pi.zod.object(shape),
      async execute(id: string, params: any) {
        const { ops, cfg } = await getLib();
        const o = ops.createOps({ grid: process.env.E2E_GRID_DIR, me: () => ops.idOfPid(process.pid), evidence: process.env.E2E_OPS_LOG, herdrSession: process.env.E2E_HERDR_SESSION });
        log('tool.call', { name, params: { ...params, brief: params?.brief?.slice(0, 120), text: params?.text?.slice(0, 120) } });
        let r: any; try { r = await def.run(o, params ?? {}, cfg.launchCfg()); } catch (e) { r = { outcome: 'failed', reason: 'internal', detail: String(e).slice(0, 200) }; }
        log('tool.result', { name, outcome: r.outcome, reason: r.reason });
        return { content: [{ type: 'text', text: JSON.stringify(r) }] };
      },
    });
  }
  pi.on('before_agent_start', async (event: any) => {
    const cur = Array.isArray(event.systemPrompt) ? event.systemPrompt : [event.systemPrompt ?? ''];
    if (cur.some((p: string) => String(p).includes(INSTRUCTIONS))) return;
    return { systemPrompt: [...cur, INSTRUCTIONS] };
  });

  for (const kind of ['session_start', 'session_switch', 'session_shutdown', 'agent_start', 'agent_end', 'tool_execution_start', 'tool_execution_end']) {
    pi.on(kind, (event: any, ctx: any) => {
      context = ctx;
      if (kind === 'tool_execution_start') active.set(event.toolCallId, event.toolName);
      if (kind === 'tool_execution_end') active.delete(event.toolCallId);
      if (kind !== 'tool_execution_start' && kind !== 'tool_execution_end') log(kind, { reason: event.reason, agent: ctx.agent?.kind });
      if (kind === 'session_start' && ctx.agent?.kind === 'main' && !child) startChild('session_start');
      if (kind === 'session_start' || kind === 'session_switch') sendIdentity();
      if (kind === 'session_shutdown') { shuttingDown = true; try { child?.stdin.end(); } catch {} }
    });
  }
}
