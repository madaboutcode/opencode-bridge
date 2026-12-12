// Stand-in for the Rust inbox helper. argv: <socketPath> <logPath>. Lines: ext->helper on stdin, helper->ext on stdout.
import net from 'node:net';
import fs from 'node:fs';
import readline from 'node:readline';
const [sock, logPath] = process.argv.slice(2);
const log = (kind, d = {}) => fs.appendFileSync(logPath, JSON.stringify({time:new Date().toISOString(), src:'helper', kind, pid:process.pid, ...d})+'\n');
log('start', {ppid:process.ppid, nodeOptionsSet:process.env.NODE_OPTIONS!==undefined, envKeys:Object.keys(process.env).sort(), argv:process.argv});
try { fs.unlinkSync(sock); } catch {}
net.createServer(c => { let b=''; c.on('data', d => { b+=d; let i; while ((i=b.indexOf('\n'))>=0) { const line=b.slice(0,i); b=b.slice(i+1); const m=JSON.parse(line); const sentAt=Date.now(); log('socket_rx',{m}); process.stdout.write(JSON.stringify({op:m.op||'deliver', n:m.n, sentAt})+'\n'); c.write('queued\n'); } }); }).listen(sock, () => log('listening',{sock}));
readline.createInterface({input:process.stdin}).on('line', line => { const m=JSON.parse(line); log('stdin_rx',{m, recvAt:Date.now(), latencyMs:Date.now()-m.extSentAt}); }).on('close', () => { log('stdin_closed'); });
for (const s of ['SIGTERM','SIGHUP','SIGINT']) process.on(s, () => { log('signal',{s}); process.exit(0); });
process.stdout.on('error', e => log('stdout_error',{code:e.code}));
process.on('exit', c => log('exit',{c}));
