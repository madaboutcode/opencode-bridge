// long-lived helper: HTTP-on-Unix inbox. usage: node helper.mjs <sock> <log>
// POST /msg -> one stdout JSON line; POST /ack -> logged. Stale socket file: probe, unlink if refused.
import http from 'node:http'; import net from 'node:net'; import fs from 'node:fs';
const [,, sock, log] = process.argv;
const L = o => fs.appendFileSync(log, JSON.stringify({at: Date.now(), pid: process.pid, ...o}) + '\n');
L({ev: 'helper.start', ppid: process.ppid, sock});
const srv = http.createServer((req, res) => { let b = ''; req.on('data', c => b += c); req.on('end', () => {
  if (req.url === '/msg') { const m = JSON.parse(b); const hw = Date.now(); process.stdout.write(JSON.stringify({t: 'recv', n: m.n, sent: m.ts, hw, pid: process.pid}) + '\n'); L({ev: 'msg.recv', n: m.n, sent: m.ts}); res.end('ok'); }
  else if (req.url === '/ack') { const a = JSON.parse(b); L({ev: 'ack.recv', n: a.n, hw: a.hw, mh: a.mh}); res.end('ok'); }
  else res.end('?'); }); });
const bind = (retry) => srv.listen(sock, () => L({ev: 'listening', afterStale: retry}));
srv.on('error', e => {
  L({ev: 'listen.error', code: e.code});
  if (e.code === 'EADDRINUSE') { const c = net.connect(sock); c.on('connect', () => { L({ev: 'sock.live-owner'}); c.destroy(); process.exit(3); }); c.on('error', ce => { L({ev: 'sock.stale', code: ce.code}); try { fs.unlinkSync(sock) } catch {} bind(true); }); }
  else process.exit(2); });
bind(false);
process.on('SIGTERM', () => { L({ev: 'SIGTERM'}); process.exit(0); });
process.on('SIGHUP', () => { L({ev: 'SIGHUP'}); process.exit(0); });
process.stdout.on('error', e => { L({ev: 'stdout.error', code: e.code}); process.exit(4); });
