// Stand-in for the shared op code (agentgrid grid ops::*). Used by send.mjs (CLI), mcp.mjs (Claude tools) and omp-ext.ts (OMP tools).
//   createOps({ grid, me: () => id|null, evidence?, herdrSession?, env? }) -> { list, send, status, interrupt, kill, launch }
// Every op returns a plain object with `outcome`. No op resends after request bytes were written.
import http from 'node:http';
import fs from 'node:fs';
import path from 'node:path';
import crypto from 'node:crypto';
import { execFileSync } from 'node:child_process';

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const ID_RE = /^\d+\.\d+$/;
const PS_ENV = { LC_ALL: 'C', PATH: '/bin:/usr/bin' };

export function startEpoch(pid) {
  try {
    const s = execFileSync('ps', ['-o', 'lstart=', '-p', String(pid)], { env: PS_ENV, encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'] }).trim();
    const t = Date.parse(s);
    return s && !Number.isNaN(t) ? Math.floor(t / 1000) : null;
  } catch { return null; }
}
export const pidAlive = (pid, start) => startEpoch(pid) === start; // pid + start time = identity
export const idOfPid = (pid) => { const s = startEpoch(pid); return s ? `${pid}.${s}` : null; };

const readJson = (p) => { try { return JSON.parse(fs.readFileSync(p, 'utf8')); } catch { return null; } };
const shq = (s) => `'${String(s).replace(/'/g, `'\\''`)}'`;

export const LIMITS = { launchWaitMs: 30000, maxSessions: 8, connectWaitMs: 1500, paneCloseWaitMs: 5000, termWaitMs: 3000, killWaitMs: 2000 };

export function createOps({ grid, me, evidence, herdrSession, limits = {}, env = process.env }) {
  const L = { ...LIMITS, ...limits };
  const entriesDir = path.join(grid, 'entries'), keysDir = path.join(grid, 'keys'), launchDir = path.join(grid, 'launches');
  const log = (rec) => { if (evidence) try { fs.appendFileSync(evidence, JSON.stringify({ time: new Date().toISOString(), src: 'ops', ...rec }) + '\n'); } catch {} };
  const done = (op, t0, rec) => { const r = { ...rec, ms: Date.now() - t0 }; log({ op, ...r }); return r; };

  const alive = (e) => pidAlive(e.pid, e.start);
  const snapshot = () => {
    const r = [];
    for (const f of fs.existsSync(entriesDir) ? fs.readdirSync(entriesDir) : []) {
      if (!f.endsWith('.json')) continue;
      const e = readJson(path.join(entriesDir, f));
      if (e) r.push({ ...e, live: alive(e) });
    }
    return r;
  };
  const resolve = (q) => {
    const s = snapshot().filter((e) => e.live);
    const m = ID_RE.test(q ?? '') ? s.filter((e) => e.id === q) : s.filter((e) => e.name === q);
    return m.length === 1 ? { ok: m[0] } : { err: m.length ? 'ambiguous' : 'not-found' };
  };

  // ---- list
  function list() {
    const mine = me();
    return { outcome: 'ok', you: mine, entries: snapshot().filter((e) => e.live).map((e) => ({ id: e.id, name: e.name, harness: e.harness, cwd: e.cwd, main: e.observation?.main, launched: !!e.launch_token, you: e.id === mine || undefined })) };
  }

  // ---- peer requests
  const call = (sockPath, route, body, key, mine, ms) => new Promise((res) => {
    const data = JSON.stringify({ v: 1, ...body });
    const req = http.request({ socketPath: sockPath, path: route, method: 'POST', headers: { 'content-type': 'application/json', 'content-length': Buffer.byteLength(data), 'agentgrid-sender': mine, 'agentgrid-key': key }, timeout: ms }, (r) => {
      let b = ''; r.on('data', (c) => (b += c));
      r.on('end', () => { try { res({ body: JSON.parse(b) }); } catch { res({ err: 'bad-response' }); } });
      r.on('error', (e) => res({ err: 'reset', code: e.code }));
      r.on('aborted', () => res({ err: 'reset', code: 'aborted' }));
    });
    req.on('timeout', () => { req.destroy(); res({ err: 'timeout' }); });
    req.on('error', (e) => res({ err: e.code === 'ECONNREFUSED' || e.code === 'ENOENT' ? 'unavailable' : 'reset', code: e.code }));
    req.end(data);
  });

  async function peer(cmd, { to, text, msg_id }) {
    const t0 = Date.now();
    const mine = me();
    const keyFile = mine && path.join(keysDir, `${mine}.json`);
    if (!mine || !fs.existsSync(keyFile)) return done(cmd, t0, { outcome: 'failed', reason: 'not-registered', hint: 'this session is not registered on the grid' });
    const key = readJson(keyFile)?.key;
    let t = resolve(to ?? '');
    // Entry missing (old inbox cleaned up, new one not yet registered) but the id's pid+start is alive: wait instead of not-found.
    if (!t.ok && t.err === 'not-found' && ID_RE.test(to ?? '') && pidAlive(Number(to.split('.')[0]), Number(to.split('.')[1]))) t = { ok: { id: to, pid: Number(to.split('.')[0]), start: Number(to.split('.')[1]), sock: null } };
    if (!t.ok) return done(cmd, t0, { outcome: 'failed', reason: t.err, to, hint: t.err === 'ambiguous' ? 'several sessions have that name; use the id from grid_list' : 'no live session with that name or id; call grid_list' });
    if (t.ok.id === mine) return done(cmd, t0, { outcome: 'failed', reason: 'self' });
    const route = { send: '/v1/send', status: '/v1/status', interrupt: '/v1/interrupt' }[cmd];
    const ms = { send: 5500, status: 2500, interrupt: 11000 }[cmd];
    const body = { to: t.ok.id, msg_id: msg_id ?? crypto.randomBytes(4).toString('hex'), text };
    let r = t.ok.sock ? await call(t.ok.sock, route, body, key, mine, ms) : { err: 'unavailable', code: 'NOENTRY' };
    // Connect wait (design change 2): ECONNREFUSED/ENOENT means no request byte was written. While the target process is alive, keep reconnecting.
    let attempts = 1, waited = 0;
    const until = Date.now() + L.connectWaitMs;
    while (r.err === 'unavailable' && Date.now() < until && pidAlive(t.ok.pid, t.ok.start)) {
      await sleep(50);
      const e2 = readJson(path.join(entriesDir, `${t.ok.id}.json`)); // entry may be missing while the new inbox starts
      if (!e2?.sock) continue;
      attempts++;
      r = await call(e2.sock, route, body, key, mine, ms);
    }
    waited = Date.now() - t0;
    const base = { target: t.ok.id, target_name: t.ok.name, msg_id: body.msg_id, attempts, ...(attempts > 1 ? { connect_wait_ms: waited } : {}) };
    if (r.err === 'unavailable') return done(cmd, t0, { ...base, outcome: 'failed', reason: 'unavailable', detail: r.code, hint: 'nothing was sent; the target is not accepting messages' });
    if (r.err) return done(cmd, t0, { ...base, outcome: 'unconfirmed', why: r.err, detail: r.code, hint: 'the message may or may not have arrived; do not resend blindly, check with grid_status' });
    const v = r.body;
    if (cmd === 'send') {
      if (v.verdict === 'confirmed') return done(cmd, t0, { ...base, outcome: 'confirmed', observation: v.observation, native_id: v.native_id });
      if (v.verdict === 'unconfirmed') return done(cmd, t0, { ...base, outcome: 'unconfirmed', why: v.why, hint: 'the message may or may not have arrived; do not resend blindly' });
      return done(cmd, t0, { ...base, outcome: 'failed', reason: v.reason, hint: v.reason === 'busy' ? 'nothing was written; retry in a moment' : undefined });
    }
    if (cmd === 'status') return done(cmd, t0, { ...base, outcome: 'ok', reachable: v.reachable, observation: v.observation, native_id: v.native_id });
    return done(cmd, t0, { ...base, outcome: v.verdict ?? 'failed', result: v });
  }
  const send = ({ to, text, msg_id }) => (typeof text === 'string' && text ? peer('send', { to, text, msg_id }) : { outcome: 'failed', reason: 'invalid', hint: 'text is required' });
  const status = ({ to }) => peer('status', { to });
  const interrupt = ({ to }) => peer('interrupt', { to });

  // ---- herdr
  const herdr = (...args) => {
    const out = execFileSync('herdr', ['--session', herdrSession, ...args], { encoding: 'utf8', timeout: 8000, stdio: ['ignore', 'pipe', 'pipe'] });
    return out.trim() ? JSON.parse(out).result : {};
  };
  const paneInfo = (pane) => { try { return herdr('pane', 'process-info', '--pane', pane).process_info; } catch { return null; } };
  const paneHasPid = (info, pid) => !!info && (info.shell_pid === pid || (info.foreground_processes ?? []).some((p) => p.pid === pid));

  // ---- launch: lock is held only for count-and-reserve (S3)
  function reserve(rec) {
    const lock = path.join(grid, 'launch.lock');
    const end = Date.now() + 2000;
    for (;;) {
      try { fs.mkdirSync(lock); break; } catch (e) {
        if (e.code !== 'EEXIST') throw e;
        let age = 0; try { age = Date.now() - fs.statSync(lock).mtimeMs; } catch {}
        if (age > 3000) { try { fs.rmdirSync(lock); } catch {} continue; } // stale lock of a dead launcher
        if (Date.now() > end) return { err: 'lock-timeout' };
      }
    }
    try {
      fs.mkdirSync(launchDir, { recursive: true, mode: 0o700 });
      const liveIds = new Set(snapshot().filter((e) => e.live).map((e) => e.id));
      let pend = 0;
      for (const f of fs.readdirSync(launchDir)) {
        if (!f.endsWith('.json')) continue;
        const r = readJson(path.join(launchDir, f));
        if (r && r.state !== 'registered' && Date.now() - r.created < 120000) pend++;
      }
      if (liveIds.size + pend >= L.maxSessions) return { err: 'limit', live: liveIds.size, pending: pend };
      fs.writeFileSync(path.join(launchDir, `${rec.token}.json`), JSON.stringify(rec), { mode: 0o600 });
      return { ok: true };
    } finally { try { fs.rmdirSync(lock); } catch {} }
  }
  const updateLaunch = (token, patch) => { const p = path.join(launchDir, `${token}.json`); const r = readJson(p); if (r) fs.writeFileSync(p, JSON.stringify({ ...r, ...patch }), { mode: 0o600 }); };

  // spec: { harness, directory, brief, name }; cfg.harnessArgv(harness) -> argv array; cfg.childEnv -> object
  async function launch({ harness, directory, brief, name }, cfg) {
    const t0 = Date.now();
    if (!herdrSession) return done('launch', t0, { outcome: 'failed', reason: 'herdr-not-configured' });
    if (!['claude', 'omp'].includes(harness)) return done('launch', t0, { outcome: 'failed', reason: 'invalid', hint: 'harness must be claude or omp' });
    if (typeof brief !== 'string' || !brief.trim()) return done('launch', t0, { outcome: 'failed', reason: 'invalid', hint: 'brief is required' });
    if (!directory || !path.isAbsolute(directory)) return done('launch', t0, { outcome: 'failed', reason: 'invalid', hint: 'directory must be an absolute path' });
    try { fs.mkdirSync(directory, { recursive: true }); } catch (e) { return done('launch', t0, { outcome: 'failed', reason: 'directory', detail: String(e.code) }); }
    const token = crypto.randomBytes(8).toString('hex');
    const nm = (name && /^[A-Za-z0-9._-]{1,32}$/.test(name)) ? name : `${harness}-${token.slice(0, 4)}`;
    if (snapshot().some((e) => e.live && e.name === nm)) return done('launch', t0, { outcome: 'failed', reason: 'name-in-use', hint: 'pick another name' });
    const caller = me();
    const rsv = reserve({ token, harness, directory, name: nm, caller, created: Date.now(), state: 'reserved' });
    if (rsv.err) return done('launch', t0, { outcome: 'failed', reason: rsv.err === 'limit' ? 'limit' : 'busy', ...rsv });
    const callerEntry = caller ? readJson(path.join(entriesDir, `${caller}.json`)) : null;
    const header = `[launched by ${callerEntry?.name ?? 'unknown'} (id=${caller ?? 'unknown'}) through Agentgrid]\n`;
    const briefFile = path.join(launchDir, `${token}.brief`);
    fs.writeFileSync(briefFile, header + brief, { mode: 0o600 });
    let pane;
    try {
      const ws = herdr('workspace', 'list').workspaces;
      const created = ws.length
        ? herdr('tab', 'create', '--workspace', ws[0].workspace_id, '--cwd', directory, '--label', nm, '--no-focus')
        : herdr('workspace', 'create', '--cwd', directory, '--label', nm, '--no-focus');
      pane = created.root_pane.pane_id;
    } catch (e) {
      try { fs.unlinkSync(path.join(launchDir, `${token}.json`)); fs.unlinkSync(briefFile); } catch {}
      return done('launch', t0, { outcome: 'failed', reason: 'herdr', detail: String(e.message).slice(0, 200), hint: 'no pane was created' });
    }
    updateLaunch(token, { pane, state: 'pane-created' }); // the pane id is recorded by the grid, never taken from env
    const childEnv = { HOME: env.HOME, PATH: cfg.path, TERM: 'xterm-256color', LANG: 'en_US.UTF-8', USER: env.USER, LOGNAME: env.LOGNAME ?? env.USER, SHELL: '/bin/zsh', AGENTGRID_GRID_DIR: grid, AGENTGRID_LAUNCH_TOKEN: token, E2E_GRID_DIR: grid, E2E_NAME: nm, ...cfg.childEnv };
    const argv = cfg.harnessArgv(harness, token);
    // the tty line limit is 1024 bytes, so the pane gets a short command that runs a 0600 script
    const script = path.join(launchDir, `${token}.sh`);
    fs.writeFileSync(script, `#!/bin/sh\nexec env -i ${Object.entries(childEnv).map(([k, v]) => `${k}=${shq(v)}`).join(' ')} ${argv.map(shq).join(' ')} "$(cat ${shq(briefFile)})"\n`, { mode: 0o700 });
    const cmd = `exec ${shq(script)}`;
    try { herdr('pane', 'run', pane, cmd); } catch (e) { return done('launch', t0, { outcome: 'unconfirmed', pane, reason: 'pane-run-failed', detail: String(e.message).slice(0, 200) }); }
    const end = Date.now() + (limits.launchWaitMs ?? L.launchWaitMs);
    while (Date.now() < end) {
      const e = snapshot().find((x) => x.launch_token === token && x.live);
      if (e) { updateLaunch(token, { state: 'registered', id: e.id }); try { fs.unlinkSync(briefFile); fs.unlinkSync(script); } catch {} return done('launch', t0, { outcome: 'launched', id: e.id, name: e.name, harness, pane, token }); }
      await sleep(100);
    }
    // Never report `failed` while the pane's process exists (S2).
    const info = paneInfo(pane);
    updateLaunch(token, { state: 'unconfirmed' });
    if (info && (info.shell_pid || (info.foreground_processes ?? []).length)) return done('launch', t0, { outcome: 'unconfirmed', pane, token, name: nm, note: 'process running, not registered', process: (info.foreground_processes ?? []).map((p) => p.cmdline?.slice(0, 80)), hint: 'the session may still register later; check grid_list. The pane is open.' });
    return done('launch', t0, { outcome: 'failed', pane, token, reason: 'process-exited', hint: 'the pane has no process' });
  }

  // ---- kill (S7)
  async function kill({ to }) {
    const t0 = Date.now();
    let t = resolve(to ?? '');
    // Entry missing (old inbox cleaned up, new one not yet registered) but the id's pid+start is alive: wait instead of not-found.
    if (!t.ok && t.err === 'not-found' && ID_RE.test(to ?? '') && pidAlive(Number(to.split('.')[0]), Number(to.split('.')[1]))) t = { ok: { id: to, pid: Number(to.split('.')[0]), start: Number(to.split('.')[1]), sock: null } };
    if (!t.ok) return done('kill', t0, { outcome: 'failed', reason: t.err, hint: 'no live session with that name or id' });
    const e = t.ok;
    if (e.id === me()) return done('kill', t0, { outcome: 'failed', reason: 'self', hint: 'a session cannot kill itself through the grid' });
    const steps = [];
    const gone = async (ms) => { const end = Date.now() + ms; while (Date.now() < end) { if (!pidAlive(e.pid, e.start)) return true; await sleep(100); } return !pidAlive(e.pid, e.start); };
    let via = null;
    // pane close only for grid-launched sessions, using the pane id from the launch record, and only if the pane holds the target pid
    const rec = e.launch_token ? readJson(path.join(launchDir, `${e.launch_token}.json`)) : null;
    if (rec?.pane) {
      const info = paneInfo(rec.pane);
      const holds = paneHasPid(info, e.pid);
      steps.push({ step: 'pane-check', pane: rec.pane, holds });
      if (holds) {
        try { herdr('pane', 'close', rec.pane); steps.push({ step: 'pane-close' }); } catch (x) { steps.push({ step: 'pane-close-failed', err: String(x.message).slice(0, 100) }); }
        if (await gone(L.paneCloseWaitMs)) via = 'pane-close';
        else steps.push({ step: 'pane-close-timeout' });
      }
    } else steps.push({ step: 'no-pane', launched: !!e.launch_token });
    if (!via) { // signal path, guarded by pid + start time
      const sig = async (s) => { if (!pidAlive(e.pid, e.start)) return; try { process.kill(e.pid, s); steps.push({ step: s }); } catch (x) { steps.push({ step: s + '-failed', err: x.code }); } };
      await sig('SIGTERM');
      if (await gone(L.termWaitMs)) via = 'sigterm';
      else { await sig('SIGKILL'); if (await gone(L.killWaitMs)) via = 'sigkill'; }
    }
    if (!via) return done('kill', t0, { outcome: 'failed', reason: 'still-running', target: e.id, steps });
    // the inbox removes its own entry; confirm
    const end = Date.now() + 3000; let entryGone = false;
    while (Date.now() < end) { if (!fs.existsSync(path.join(entriesDir, `${e.id}.json`))) { entryGone = true; break; } await sleep(100); }
    if (rec) { try { fs.unlinkSync(path.join(launchDir, `${e.launch_token}.json`)); } catch {} }
    return done('kill', t0, { outcome: 'killed', target: e.id, target_name: e.name, via, pid_gone: !pidAlive(e.pid, e.start), registry_entry_gone: entryGone, steps });
  }

  return { list, send, status, interrupt, kill, launch, snapshot, resolve };
}
