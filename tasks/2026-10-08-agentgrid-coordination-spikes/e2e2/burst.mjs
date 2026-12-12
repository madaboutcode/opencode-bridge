// usage: node burst.mjs --grid-dir D --as ID --to ID --n N --tag T  (N concurrent POST /v1/send from one process)
import http from 'node:http'; import fs from 'node:fs'; import path from 'node:path';
const A = {}; const a = process.argv.slice(2); for (let i = 0; i < a.length; i += 2) A[a[i].slice(2)] = a[i + 1];
const here = path.dirname(new URL(import.meta.url).pathname);
const key = JSON.parse(fs.readFileSync(path.join(A['grid-dir'], 'keys', `${A.as}.json`), 'utf8')).key;
const ent = JSON.parse(fs.readFileSync(path.join(A['grid-dir'], 'entries', `${A.to}.json`), 'utf8'));
const one = (i) => new Promise((resolve) => {
  const t0 = Date.now(); const msg_id = `${A.tag}${String(i).padStart(3, '0')}`;
  const data = JSON.stringify({ v: 1, to: A.to, msg_id, text: `E2E burst ${A.tag} n=${i}. Reply with just: ok` });
  const r = http.request({ socketPath: ent.sock, path: '/v1/send', method: 'POST', timeout: 6000, headers: { 'content-length': Buffer.byteLength(data), 'agentgrid-sender': A.as, 'agentgrid-key': key } }, (res) => { let b = ''; res.on('data', (c) => (b += c)); res.on('end', () => { const v = JSON.parse(b); resolve({ i, msg_id, ms: Date.now() - t0, verdict: v.verdict, reason: v.reason ?? v.why }); }); });
  r.on('error', (e) => resolve({ i, msg_id, ms: Date.now() - t0, verdict: 'error', reason: e.code })); r.on('timeout', () => { r.destroy(); resolve({ i, msg_id, ms: Date.now() - t0, verdict: 'timeout' }); });
  r.end(data);
});
const res = await Promise.all(Array.from({ length: Number(A.n) }, (_, i) => one(i)));
const tally = {}; for (const r of res) { const k = r.verdict + (r.reason ? ':' + r.reason : ''); tally[k] = (tally[k] ?? 0) + 1; }
const o = { time: new Date().toISOString(), src: 'burst', tag: A.tag, to: A.to, n: res.length, tally, ms_max: Math.max(...res.map((r) => r.ms)), ms_p50: res.map((r) => r.ms).sort((x, y) => x - y)[Math.floor(res.length / 2)], results: res };
fs.appendFileSync(path.join(here, 'raw', 'burst.jsonl'), JSON.stringify(o) + '\n'); console.log(JSON.stringify({ ...o, results: undefined }));
