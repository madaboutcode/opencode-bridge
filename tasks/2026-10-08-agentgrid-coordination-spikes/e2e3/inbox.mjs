// Stand-in for `agentgrid grid inbox`. One per harness session; identity = harness pid + OS start time.
// usage: node inbox.mjs --grid-dir D --harness claude|omp [--name N] [--log FILE] [--cleanup-delay-ms N]
import http from 'node:http';
import net from 'node:net';
import fs from 'node:fs';
import path from 'node:path';
import crypto from 'node:crypto';
import readline from 'node:readline';
import { execFileSync } from 'node:child_process';

const A = Object.fromEntries(process.argv.slice(2).reduce((acc, v, i, a) => (v.startsWith('--') ? [...acc, [v.slice(2), a[i + 1]]] : acc), []));
const GRID = A['grid-dir'];
const HARNESS = A.harness;
const LOG = A.log;
const LAUNCH_TOKEN = A['launch-token'] && /^[0-9a-f]{16}$/.test(A['launch-token']) ? A['launch-token'] : null;
const CLEANUP_DELAY = Number(A['cleanup-delay-ms'] || 0);
const SEND_DEADLINE_MS = 5000, ADAPTER_DEADLINE_MS = 4750, STATUS_DEADLINE_MS = 1000, INTERRUPT_DEADLINE_MS = 10000;
const CAP = 16, MAX_BODY = 64 * 1024;
const NAME_RE = /^[A-Za-z0-9._-]{1,32}$/;
const nonce = crypto.randomBytes(4).toString('hex');
const adapterToken = crypto.randomBytes(16).toString('hex');
const PPID = process.ppid;

const elog = (kind, d = {}) => {
  if (!LOG) return;
  try { fs.appendFileSync(LOG, JSON.stringify({ time: new Date().toISOString(), src: 'inbox', harness: HARNESS, pid: process.pid, nonce, kind, ...d }) + '\n'); } catch {}
};
const die = (code, why) => { elog('exit', { code, why }); process.exit(code); };

if (!GRID || !['claude', 'omp'].includes(HARNESS)) die(64, 'usage');
if (PPID <= 1) die(2, 'orphan-at-start');

export function startEpoch(pid) {
  const s = execFileSync('ps', ['-o', 'lstart=', '-p', String(pid)], { env: { LC_ALL: 'C', PATH: '/bin:/usr/bin' }, encoding: 'utf8' }).trim();
  const t = Date.parse(s);
  if (!s || Number.isNaN(t)) throw new Error('unparsable lstart: ' + s);
  return Math.floor(t / 1000);
}
const ID = `${PPID}.${startEpoch(PPID)}`;
const safeName = (n) => (n && NAME_RE.test(n) ? n : (String(n || HARNESS).replace(/[^A-Za-z0-9._-]/g, '_').slice(0, 32) || HARNESS));
const NAME = safeName(A.name);

// ---- private dirs
const D = { entries: path.join(GRID, 'entries'), keys: path.join(GRID, 'keys'), inbox: path.join(GRID, 'inbox') };
for (const p of [GRID, ...Object.values(D)]) {
  fs.mkdirSync(p, { recursive: true, mode: 0o700 });
  const st = fs.lstatSync(p);
  if (st.isSymbolicLink() || st.uid !== process.getuid() || (st.mode & 0o077)) die(2, 'grid-dir-unsafe ' + p);
}
const entryPath = path.join(D.entries, `${ID}.json`);
const keyPath = path.join(D.keys, `${ID}.json`);
const sockPath = path.join(D.inbox, `${ID}.${nonce}.sock`);
if (Buffer.byteLength(sockPath) > 100) die(2, 'sock-path-too-long');

const atomicWrite = (p, data, mode) => {
  const tmp = `${p}.${nonce}.tmp`;
  fs.writeFileSync(tmp, data, { mode });
  fs.renameSync(tmp, p);
};
const readJson = (p) => { try { return JSON.parse(fs.readFileSync(p, 'utf8')); } catch { return null; } };
const probe = (sock) => new Promise((res) => {
  const c = net.connect(sock);
  c.once('connect', () => { c.destroy(); res(true); });
  c.once('error', () => res(false));
});

// ---- state
let obs = { at: Date.now(), main: 'unknown', tools: [], children: [], waiting: 'unknown' };
let nativeId = null, cwd = null;
let lastEntryWrite = 0, entryTimer = null;
const pending = new Map(); // msg_id|req_id -> resolve
let inflight = 0;
let shuttingDown = false;

const entryObj = () => ({ v: 1, id: ID, harness: HARNESS, pid: PPID, start: Number(ID.split('.')[1]), native_id: nativeId, cwd, name: NAME, launch_token: LAUNCH_TOKEN, sock: sockPath, nonce, observation: obs, updated_at: Date.now() });
const writeEntry = () => {
  if (shuttingDown) return;
  lastEntryWrite = Date.now();
  try { atomicWrite(entryPath, JSON.stringify(entryObj()), 0o600); } catch (e) { elog('entry-write-failed', { err: String(e) }); }
};
const scheduleEntry = () => {
  if (entryTimer || shuttingDown) return;
  entryTimer = setTimeout(() => { entryTimer = null; writeEntry(); }, Math.max(0, 1000 - (Date.now() - lastEntryWrite)));
};

// ---- adapter channel (down: stdout lines)
const down = (o) => {
  try { process.stdout.write(JSON.stringify(o) + '\n', (err) => { if (err) shutdown(4, 'stdout-write-' + err.code); }); } catch (e) { shutdown(4, 'stdout-throw'); }
};
process.stdout.on('error', (e) => shutdown(4, 'stdout-error-' + e.code));

const waitFor = (key, ms) => new Promise((resolve) => {
  const t = setTimeout(() => { pending.delete(key); resolve(null); }, ms);
  pending.set(key, (v) => { clearTimeout(t); pending.delete(key); resolve(v); });
});

function handleUp(m) {
  switch (m.t) {
    case 'ack': case 'refuse': pending.get(m.msg_id)?.(m); if (m.observation) { obs = m.observation; scheduleEntry(); } break;
    case 'observation': if (m.observation) { obs = m.observation; scheduleEntry(); } if (m.req_id) pending.get(m.req_id)?.(m); break;
    case 'interrupt-result': pending.get(m.req_id)?.(m); break;
    case 'identity': nativeId = m.native_id ?? nativeId; cwd = m.cwd ?? cwd; scheduleEntry(); break;
    case 'log': elog('adapter-log', m.data ?? {}); break;
    default: elog('unknown-up', { t: m.t });
  }
}
if (HARNESS === 'omp') {
  const rl = readline.createInterface({ input: process.stdin });
  rl.on('line', (l) => { try { handleUp(JSON.parse(l)); } catch (e) { elog('bad-up-line', { err: String(e) }); } });
  process.stdin.on('end', () => shutdown(0, 'stdin-eof'));
}

// ---- rendering (B3): body lines are quoted, control chars stripped, name restricted
const CTRL = new RegExp('[\\u0000-\\u0008\\u000b\\u000c\\u000e-\\u001f\\u007f\\u0085\\u2028\\u2029]', 'g');
export function render({ name, harness, id, msg_id, text }) {
  const lines = String(text).replace(CTRL, '').replace(/\r\n?/g, '\n').split('\n');
  return `[grid message from ${safeName(name)} (${safeName(harness)}) id=${String(id).replace(/[^0-9.]/g, '')} msg=${String(msg_id).replace(/[^A-Za-z0-9]/g, '').slice(0, 16)}]\n` +
    lines.map((l) => '> ' + l).join('\n') + `\n[end grid message msg=${String(msg_id).replace(/[^A-Za-z0-9]/g, '').slice(0, 16)}]`;
}

// ---- HTTP
const send = (res, code, o) => { if (res.writableEnded || res.destroyed) return; res.writeHead(code, { 'content-type': 'application/json' }); res.end(JSON.stringify(o)); };
const readBody = (req) => new Promise((resolve, reject) => {
  let n = 0; const ch = [];
  const t = setTimeout(() => reject(new Error('frame-timeout')), 2000);
  req.on('data', (c) => { n += c.length; if (n > MAX_BODY + 4096) { clearTimeout(t); reject(new Error('over-limit')); req.destroy(); } else ch.push(c); });
  req.on('end', () => { clearTimeout(t); resolve(Buffer.concat(ch).toString('utf8')); });
  req.on('error', reject);
});
function authSender(req) {
  const sid = req.headers['agentgrid-sender'], key = req.headers['agentgrid-key'];
  if (!sid || !key || !/^[0-9.]+$/.test(sid)) return null;
  const k = readJson(path.join(D.keys, `${sid}.json`));
  if (!k?.key) return null;
  const a = Buffer.from(String(key)), b = Buffer.from(k.key);
  if (a.length !== b.length || !crypto.timingSafeEqual(a, b)) return null;
  const e = readJson(path.join(D.entries, `${sid}.json`));
  return { id: sid, name: e?.name ?? 'unknown', harness: e?.harness ?? 'unknown' };
}

async function handlePeer(req, res) {
  const sender = authSender(req);
  if (!sender) return send(res, 401, { verdict: 'failed', reason: 'unauthorized' });
  let body;
  try { body = JSON.parse(await readBody(req) || '{}'); } catch (e) { return send(res, 400, { verdict: 'failed', reason: e.message === 'over-limit' ? 'over-limit' : 'invalid' }); }
  if (body.v !== 1) return send(res, 400, { verdict: 'failed', reason: 'version' });
  if (body.to !== ID) return send(res, 400, { verdict: 'failed', reason: 'not-addressee' });
  if (req.url === '/v1/send') {
    if (typeof body.text !== 'string' || !body.msg_id || Buffer.byteLength(body.text) > MAX_BODY) return send(res, 400, { verdict: 'failed', reason: Buffer.byteLength(String(body.text)) > MAX_BODY ? 'over-limit' : 'invalid' });
    const rendered = render({ name: sender.name, harness: sender.harness, id: sender.id, msg_id: body.msg_id, text: body.text });
    const w = waitFor(body.msg_id, ADAPTER_DEADLINE_MS);
    elog('deliver', { msg_id: body.msg_id, from: sender.id });
    down({ t: 'deliver', msg_id: body.msg_id, rendered });
    const r = await w;
    if (!r) { elog('deadline', { msg_id: body.msg_id }); return send(res, 200, { verdict: 'unconfirmed', why: 'adapter-no-ack' }); }
    if (r.t === 'refuse') return send(res, 200, { verdict: 'failed', reason: r.reason ?? 'refused' });
    return send(res, 200, { verdict: 'confirmed', observation: r.observation ?? obs, native_id: nativeId });
  }
  if (req.url === '/v1/status') {
    const req_id = crypto.randomBytes(4).toString('hex');
    const w = waitFor(req_id, STATUS_DEADLINE_MS);
    down({ t: 'status', req_id });
    const r = await w;
    if (!r) return send(res, 200, { reachable: false, observation: obs, native_id: nativeId, why: 'adapter-no-answer' });
    return send(res, 200, { reachable: true, observation: r.observation, native_id: nativeId });
  }
  if (req.url === '/v1/interrupt') {
    const req_id = crypto.randomBytes(4).toString('hex');
    const w = waitFor(req_id, INTERRUPT_DEADLINE_MS);
    down({ t: 'interrupt', req_id });
    const r = await w;
    if (!r) return send(res, 200, { verdict: 'unconfirmed', why: 'adapter-no-answer' });
    const { t, req_id: _r, ...rest } = r;
    return send(res, 200, rest);
  }
  return send(res, 404, { verdict: 'failed', reason: 'invalid' });
}

const server = http.createServer(async (req, res) => {
  try {
    if (shuttingDown) return send(res, 503, { verdict: 'failed', reason: 'shutting-down' });
    if (req.url === '/v1/adapter') { // excluded from the cap (B2)
      if (req.headers['agentgrid-adapter-token'] !== adapterToken) return send(res, 401, { reason: 'unauthorized' });
      const m = JSON.parse(await readBody(req)); handleUp(m); return send(res, 200, { ok: true });
    }
    if (inflight >= CAP) { elog('busy'); return send(res, 503, { verdict: 'failed', reason: 'busy' }); }
    inflight++;
    try { await handlePeer(req, res); } finally { inflight--; }
  } catch (e) { elog('handler-error', { err: String(e) }); send(res, 500, { verdict: 'failed', reason: 'invalid' }); }
});

// ---- shutdown (B1): delete only files that still carry my nonce
let shutdownOnce = false;
// keepEntry (SIGTERM only, e2e3): Claude SIGTERMs the inbox on a reload; leave entry and key so name lookup works during the gap. Delete only my own socket.
function shutdown(code, why, keepEntry = false) {
  if (shutdownOnce) return; shutdownOnce = true; shuttingDown = true;
  elog('shutdown-begin', { why });
  try { server.close(); server.closeAllConnections(); } catch {}
  const cleanup = () => {
    const e = readJson(entryPath), k = readJson(keyPath);
    if (!keepEntry) {
      if (e?.nonce === nonce) try { fs.unlinkSync(entryPath); } catch {}
      if (k?.nonce === nonce) try { fs.unlinkSync(keyPath); } catch {}
    }
    try { fs.unlinkSync(sockPath); } catch {}
    elog('shutdown-cleaned', { entry_was_mine: e?.nonce === nonce, key_was_mine: k?.nonce === nonce, kept_entry: keepEntry });
    process.exit(code);
  };
  CLEANUP_DELAY ? setTimeout(cleanup, CLEANUP_DELAY) : cleanup();
}
for (const sg of ['SIGTERM', 'SIGHUP', 'SIGINT']) process.on(sg, () => elog('signal', { sig: sg }));
process.on('SIGTERM', () => shutdown(0, 'SIGTERM', true));
process.on('SIGHUP', () => shutdown(0, 'SIGHUP'));
process.on('SIGINT', () => shutdown(0, 'SIGINT'));

// ---- start
(async () => {
  // a live holder of this identity from another instance: wait up to 2 s, then stand down (S2.5)
  const prev = readJson(entryPath);
  if (prev?.sock && prev.nonce !== nonce) {
    const end = Date.now() + 2000;
    while (await probe(prev.sock)) { if (Date.now() > end) die(3, 'stand-down: live holder ' + prev.nonce); await new Promise((r) => setTimeout(r, 50)); }
  }
  const oldKey = readJson(keyPath);
  const key = oldKey?.key ?? crypto.randomBytes(32).toString('hex');
  atomicWrite(keyPath, JSON.stringify({ id: ID, key, nonce }), 0o600);
  await new Promise((resolve, reject) => { server.once('error', reject); server.listen(sockPath, resolve); });
  for (const f of fs.readdirSync(D.inbox)) { // stale sockets of earlier instances of this identity
    if (f.startsWith(ID + '.') && f.endsWith('.sock') && path.join(D.inbox, f) !== sockPath && !(await probe(path.join(D.inbox, f)))) try { fs.unlinkSync(path.join(D.inbox, f)); } catch {}
  }
  writeEntry();
  elog('listening', { id: ID, sock: sockPath, reused_key: !!oldKey });
  down({ t: 'hello', id: ID, adapter_token: adapterToken, sock: sockPath, nonce });
  setInterval(() => { // parent-gone watch
    if (process.ppid !== PPID) return shutdown(0, 'ppid-changed');
    try { process.kill(PPID, 0); } catch { shutdown(0, 'parent-gone'); }
  }, 500).unref?.();
  setInterval(() => { if (Date.now() - lastEntryWrite > 5000) writeEntry(); }, 2000).unref?.();
})().catch((e) => die(1, 'start-failed ' + e));
