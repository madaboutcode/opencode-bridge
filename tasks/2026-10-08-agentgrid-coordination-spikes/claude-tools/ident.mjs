// shared: ancestry + env key names + registry match. Never emits env values except allowlisted non-secret ones.
import { execFileSync } from 'node:child_process'; import fs from 'node:fs'; import os from 'node:os';
const ps = pid => { try { const o = execFileSync('ps', ['-o', 'pid=,ppid=,lstart=,command=', '-p', String(pid)], { encoding: 'utf8' }).trim(); const m = o.match(/^(\d+)\s+(\d+)\s+(\w{3} \w{3}\s+\d+ [\d:]+ \d{4})\s+(.*)$/); return m ? { pid: +m[1], ppid: +m[2], lstart: m[3], startMs: Date.parse(m[3]), cmd: m[4].split(' ').slice(0, 3).join(' ').slice(0, 80) } : null } catch { return null } };
const SHOW = new Set(['CLAUDECODE', 'CLAUDE_CODE_ENTRYPOINT', 'CLAUDE_PROJECT_DIR', 'CLAUDE_PLUGIN_ROOT', 'CLAUDE_CODE_SESSION_ID', 'CLAUDE_SESSION_ID', 'CLAUDE_CODE_PID', 'CLAUDE_PID', 'CMUX_CLAUDE_PID']);
export function snapshot() {
  const chain = []; let p = ps(process.pid);
  while (p && chain.length < 12) { chain.push(p); if (p.ppid <= 1) break; p = ps(p.ppid) }
  const dir = `${os.homedir()}/.claude/sessions`; const reg = {};
  for (const f of fs.readdirSync(dir)) if (f.endsWith('.json')) { try { const d = JSON.parse(fs.readFileSync(`${dir}/${f}`, 'utf8')); reg[d.pid] = { sessionId: d.sessionId, startedAt: d.startedAt, procStart: d.procStart, kind: d.kind } } catch {} }
  const anc = chain.filter(c => reg[c.pid]).map(c => ({ pid: c.pid, ...reg[c.pid], psStartMs: c.startMs, birthDeltaMs: c.startMs - reg[c.pid].startedAt }));
  const env = Object.keys(process.env).sort(); const interesting = env.filter(k => /^(CLAUDE|MCP|ANTHROPIC_(?!API|AUTH)|CMUX|TMUX|TERM_|NODE_OPTIONS)/.test(k));
  const vals = Object.fromEntries([...SHOW].filter(k => process.env[k] !== undefined).map(k => [k, process.env[k]]));
  return { self: process.pid, ppid: process.ppid, cwd: process.cwd(), chain, registryAncestors: anc, registryPids: Object.keys(reg).map(Number), envKeyCount: env.length, interestingEnvKeys: interesting, allowlistedEnvValues: vals };
}
