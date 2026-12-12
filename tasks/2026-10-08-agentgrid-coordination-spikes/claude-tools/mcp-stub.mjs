// stub stdio MCP server. logs identity snapshot to /tmp/claude-tools-mcp/<pid>.jsonl
import fs from 'node:fs'; import readline from 'node:readline'; import { snapshot } from './ident.mjs';
fs.mkdirSync('/tmp/claude-tools-mcp', { recursive: true });
const log = o => fs.appendFileSync(`/tmp/claude-tools-mcp/${process.pid}.jsonl`, JSON.stringify({ at: Date.now(), ...o }) + '\n');
log({ ev: 'start', argv: process.argv.slice(2), snap: snapshot() });
process.on('SIGTERM', () => { log({ ev: 'SIGTERM' }); process.exit(0) });
process.on('SIGHUP', () => { log({ ev: 'SIGHUP' }); process.exit(0) });
const rl = readline.createInterface({ input: process.stdin });
rl.on('close', () => { log({ ev: 'stdin-closed' }); process.exit(0) });
const send = o => process.stdout.write(JSON.stringify({ jsonrpc: '2.0', ...o }) + '\n');
rl.on('line', l => { let m; try { m = JSON.parse(l) } catch { return } log({ ev: 'rpc', method: m.method });
  if (m.method === 'initialize') send({ id: m.id, result: { protocolVersion: m.params?.protocolVersion ?? '2025-06-18', capabilities: { tools: {} }, serverInfo: { name: 'idstub', version: '0.0.1' } } });
  else if (m.method === 'tools/list') send({ id: m.id, result: { tools: [{ name: 'whoami', description: 'identity probe', inputSchema: { type: 'object', properties: {} } }] } });
  else if (m.method === 'tools/call') send({ id: m.id, result: { content: [{ type: 'text', text: JSON.stringify({ sessionId: process.env.CLAUDE_CODE_SESSION_ID, ppid: process.ppid, pid: process.pid }) }] } });
  else if (m.id !== undefined) send({ id: m.id, result: {} }) });
