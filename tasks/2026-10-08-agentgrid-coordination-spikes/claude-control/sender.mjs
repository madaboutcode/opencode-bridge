// usage: node sender.mjs <sock> <log> <firstN> <count> <interval_ms>; POST /msg, log client view
import http from 'node:http'; import fs from 'node:fs';
const [,, sock, log, first, count, iv] = process.argv;
const L = o => fs.appendFileSync(log, JSON.stringify({at: Date.now(), who: 'sender', ...o}) + '\n');
let i = 0; const one = () => new Promise(done => { const n = Number(first) + i++; const ts = Date.now(); const body = JSON.stringify({n, ts});
  const req = http.request({socketPath: sock, path: '/msg', method: 'POST', timeout: 5000}, res => { res.resume(); res.on('end', () => { L({ev: 'send.ok', n, ts, ms: Date.now() - ts, status: res.statusCode}); done() }) });
  req.on('timeout', () => { L({ev: 'send.timeout', n, ts}); req.destroy(); });
  req.on('error', e => { L({ev: 'send.error', n, ts, ms: Date.now() - ts, code: e.code}); done() });
  req.end(body); });
(async () => { for (let k = 0; k < Number(count); k++) { await one(); await new Promise(r => setTimeout(r, Number(iv))) } })();
