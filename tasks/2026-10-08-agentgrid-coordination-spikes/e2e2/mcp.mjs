// Claude-side agent tools: stdio MCP server started from the plugin manifest. The caller is bound per call from ppid (the Claude process) + the registry.
import readline from 'node:readline';
import fs from 'node:fs';
import path from 'node:path';
import { createOps, idOfPid } from './ops.mjs';
import { launchCfg } from './launchcfg.mjs';
import { TOOLS, INSTRUCTIONS, jsonSchema } from './tools.mjs';

const GRID = process.env.E2E_GRID_DIR;
const EVID = process.env.E2E_OPS_LOG;
const here = path.dirname(new URL(import.meta.url).pathname);
const elog = (o) => { if (EVID) try { fs.appendFileSync(EVID, JSON.stringify({ time: new Date().toISOString(), src: 'mcp', pid: process.pid, ...o }) + '\n'); } catch {} };
const bind = () => { const pid = process.ppid; return pid > 1 ? idOfPid(pid) : null; };
const ops = GRID ? createOps({ grid: GRID, me: bind, evidence: EVID, herdrSession: process.env.E2E_HERDR_SESSION }) : null;
const cfg = launchCfg();
process.on('SIGTERM', () => process.exit(0));
const rl = readline.createInterface({ input: process.stdin });
rl.on('close', () => process.exit(0));
const out = (o) => process.stdout.write(JSON.stringify({ jsonrpc: '2.0', ...o }) + '\n');
rl.on('line', async (l) => {
  let m; try { m = JSON.parse(l); } catch { return; }
  if (m.method === 'initialize') return out({ id: m.id, result: { protocolVersion: m.params?.protocolVersion ?? '2025-06-18', capabilities: { tools: {} }, serverInfo: { name: 'agentgrid', version: '0.0.1' }, instructions: INSTRUCTIONS } });
  if (m.method === 'tools/list') return out({ id: m.id, result: { tools: TOOLS.map((t) => ({ name: t.name, description: t.description, inputSchema: jsonSchema(t) })) } });
  if (m.method === 'tools/call') {
    const t = TOOLS.find((x) => x.name === m.params?.name);
    const args = m.params?.arguments ?? {};
    const caller = bind();
    elog({ kind: 'call', tool: m.params?.name, args: { ...args, brief: args.brief?.slice(0, 120), text: args.text?.slice(0, 120) }, caller, session_env: process.env.CLAUDE_CODE_SESSION_ID });
    if (!t) return out({ id: m.id, result: { isError: true, content: [{ type: 'text', text: 'unknown tool' }] } });
    if (!ops) return out({ id: m.id, result: { isError: true, content: [{ type: 'text', text: 'grid unavailable: no grid dir configured' }] } });
    let r; try { r = await t.run(ops, args, cfg); } catch (e) { r = { outcome: 'failed', reason: 'internal', detail: String(e).slice(0, 200) }; }
    elog({ kind: 'result', tool: t.name, outcome: r.outcome, reason: r.reason });
    return out({ id: m.id, result: { content: [{ type: 'text', text: JSON.stringify(r) }] } });
  }
  if (m.id !== undefined) out({ id: m.id, result: {} });
});
