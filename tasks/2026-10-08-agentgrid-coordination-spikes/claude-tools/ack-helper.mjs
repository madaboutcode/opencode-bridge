// POST /msg holds the response until the mod POSTs /ack for that n; no ack in 2000 ms -> 504. usage: node ack-helper.mjs <sock> <log>
import http from 'node:http'; import net from 'node:net'; import fs from 'node:fs';
const [,, sock, log] = process.argv; const pend = new Map();
const L = o => fs.appendFileSync(log, JSON.stringify({ at: Date.now(), pid: process.pid, ...o }) + '\n');
L({ ev: 'helper.start', ppid: process.ppid });
const srv = http.createServer((req, res) => { let b = ''; req.on('data', c => b += c); req.on('end', () => {
  if (req.url === '/msg') { const m = JSON.parse(b); const hw = Date.now(); pend.set(m.n, { res, hw, t: setTimeout(() => { if (pend.delete(m.n)) { L({ ev: 'ack.timeout', n: m.n }); res.statusCode = 504; res.end('no ack') } }, 2000) });
    process.stdout.write(JSON.stringify({ n: m.n, hw, pid: process.pid }) + '\n'); L({ ev: 'msg.recv', n: m.n }) }
  else if (req.url === '/ack') { const a = JSON.parse(b); const p = pend.get(a.n); L({ ev: 'ack.recv', n: a.n, held: !!p }); if (p) { clearTimeout(p.t); pend.delete(a.n); p.res.end('delivered') } res.end('ok') }
  else res.end('?') }) });
const bind = r => srv.listen(sock, () => L({ ev: 'listening', afterStale: r }));
srv.on('error', e => { L({ ev: 'listen.error', code: e.code });
  if (e.code === 'EADDRINUSE') { const c = net.connect(sock); c.on('connect', () => { c.destroy(); process.exit(3) }); c.on('error', () => { try { fs.unlinkSync(sock) } catch {} bind(true) }) } else process.exit(2) });
bind(false);
process.on('SIGTERM', () => { L({ ev: 'SIGTERM', pending: [...pend.keys()] }); process.exit(0) });
process.stdout.on('error', e => { L({ ev: 'stdout.error', code: e.code }); process.exit(4) });
