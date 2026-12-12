// Stand-in for the agent tools. usage:
//   node send.mjs --grid-dir D --as <id|name> list
//   node send.mjs --grid-dir D --as <id|name> send --to <id|name> --text T [--msg-id X]
//   node send.mjs --grid-dir D --as <id|name> status|interrupt --to <id|name>
import http from 'node:http';
import fs from 'node:fs';
import path from 'node:path';
import crypto from 'node:crypto';
import { execFileSync } from 'node:child_process';

const argv = process.argv.slice(2);
const cmd = argv.find((a) => ['list', 'send', 'status', 'interrupt'].includes(a));
const A = {};
for (let i = 0; i < argv.length; i++) if (argv[i].startsWith('--')) A[argv[i].slice(2)] = argv[i + 1];
const GRID = A['grid-dir'] ?? process.env.E2E_GRID_DIR;
const EVID = A.evidence ?? process.env.E2E_EVIDENCE ?? path.join(path.dirname(new URL(import.meta.url).pathname), 'raw', 'send.jsonl');
const T0 = Date.now();

const out = (o) => {
  const r = { time: new Date().toISOString(), src: 'send', as: A.as, cmd, to: A.to, ms: Date.now() - T0, ...o };
  try { fs.appendFileSync(EVID, JSON.stringify({ ...r, text: undefined, text_head: A.text?.slice(0, 80) }) + '\n'); } catch {}
  console.log(JSON.stringify(r)); process.exit(0);
};
const alive = (e) => {
  try {
    const s = execFileSync('ps', ['-o', 'lstart=', '-p', String(e.pid)], { env: { LC_ALL: 'C', PATH: '/bin:/usr/bin' }, encoding: 'utf8' }).trim();
    return Math.floor(Date.parse(s) / 1000) === e.start;
  } catch { return false; }
};
const snapshot = () => {
  const dir = path.join(GRID, 'entries'); const r = [];
  for (const f of fs.existsSync(dir) ? fs.readdirSync(dir) : []) {
    if (!f.endsWith('.json')) continue;
    try { const e = JSON.parse(fs.readFileSync(path.join(dir, f), 'utf8')); r.push({ ...e, live: alive(e) }); } catch {}
  }
  return r;
};
const resolve = (q) => {
  const s = snapshot().filter((e) => e.live);
  const m = /^\d+\.\d+$/.test(q) ? s.filter((e) => e.id === q) : s.filter((e) => e.name === q);
  return m.length === 1 ? { ok: m[0] } : { err: m.length ? 'ambiguous' : 'not-found' };
};
const asId = () => {
  if (/^\d+\.\d+$/.test(A.as ?? '')) return A.as;
  const r = resolve(A.as); return r.ok?.id;
};

if (!GRID) out({ outcome: 'failed', reason: 'no-grid-dir' });
if (cmd === 'list') out({ outcome: 'ok', entries: snapshot().map(({ id, name, harness, live, native_id, cwd, observation }) => ({ id, name, harness, live, native_id, main: observation?.main })) });

const me = asId();
const keyFile = me && path.join(GRID, 'keys', `${me}.json`);
if (!me || !fs.existsSync(keyFile)) out({ outcome: 'failed', reason: 'not-registered' });
const key = JSON.parse(fs.readFileSync(keyFile, 'utf8')).key;

const call = (sockPath, route, body, ms) => new Promise((resolve) => {
  const data = JSON.stringify({ v: 1, ...body });
  const req = http.request({ socketPath: sockPath, path: route, method: 'POST', headers: { 'content-type': 'application/json', 'content-length': Buffer.byteLength(data), 'agentgrid-sender': me, 'agentgrid-key': key }, timeout: ms }, (res) => {
    let b = ''; res.on('data', (c) => (b += c));
    res.on('end', () => { try { resolve({ body: JSON.parse(b), http: res.statusCode }); } catch { resolve({ err: 'bad-response' }); } });
    res.on('error', (e) => resolve({ err: 'reset', code: e.code }));
    res.on('aborted', () => resolve({ err: 'reset', code: 'aborted' }));
  });
  req.on('timeout', () => { req.destroy(); resolve({ err: 'timeout' }); });
  req.on('error', (e) => resolve({ err: e.code === 'ECONNREFUSED' || e.code === 'ENOENT' ? 'unavailable' : 'reset', code: e.code }));
  req.end(data);
});

let t = resolve(A.to ?? '');
if (!t.ok) out({ outcome: 'failed', reason: t.err });
if (t.ok.id === me) out({ outcome: 'failed', reason: 'self' });
const route = { send: '/v1/send', status: '/v1/status', interrupt: '/v1/interrupt' }[cmd];
const ms = { send: 5500, status: 2500, interrupt: 11000 }[cmd];
const body = { to: t.ok.id, msg_id: A['msg-id'] ?? crypto.randomBytes(4).toString('hex'), text: A.text };
let r = await call(t.ok.sock, route, body, ms);
let reread = false;
if (r.err === 'unavailable') { // one registry re-read, one more connect; nothing was written yet, so this is safe
  reread = true; const t2 = resolve(t.ok.id);
  if (t2.ok) r = await call(t2.ok.sock, route, { ...body, to: t2.ok.id }, ms);
}
const base = { target: t.ok.id, target_name: t.ok.name, msg_id: body.msg_id, reread };
if (r.err === 'unavailable') out({ ...base, outcome: 'failed', reason: 'unavailable', detail: r.code });
if (r.err) out({ ...base, outcome: 'unconfirmed', why: r.err, detail: r.code }); // written, no verdict
const v = r.body;
if (cmd === 'send') {
  if (v.verdict === 'confirmed') out({ ...base, outcome: 'confirmed', observation: v.observation, native_id: v.native_id });
  if (v.verdict === 'unconfirmed') out({ ...base, outcome: 'unconfirmed', why: v.why });
  out({ ...base, outcome: 'failed', reason: v.reason });
}
if (cmd === 'status') out({ ...base, outcome: 'ok', reachable: v.reachable, observation: v.observation, native_id: v.native_id });
out({ ...base, outcome: v.verdict ?? 'failed', result: v });
