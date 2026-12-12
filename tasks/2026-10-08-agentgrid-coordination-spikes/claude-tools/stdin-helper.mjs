// usage: node stdin-helper.mjs <log>. Logs fd0 fstat, whether stdin reaches EOF in 2 s, signals, ppid changes. Never exits on its own.
import fs from 'node:fs';
const log = process.argv[2]; const t0 = Date.now();
const L = o => fs.appendFileSync(log, JSON.stringify({ at: Date.now(), pid: process.pid, ...o }) + '\n');
const kind = st => st.isFIFO() ? 'fifo' : st.isSocket() ? 'socket' : st.isCharacterDevice() ? 'chardev' : st.isFile() ? 'file' : 'other';
let devnull = null; try { const n = fs.statSync('/dev/null'); devnull = { rdev: n.rdev } } catch {}
const s0 = fs.fstatSync(0); const s1 = fs.fstatSync(1); const s2 = fs.fstatSync(2);
L({ ev: 'start', ppid: process.ppid, fd0: { kind: kind(s0), rdev: s0.rdev, size: s0.size }, fd1: kind(s1), fd2: kind(s2), devnullRdev: devnull?.rdev, fd0IsDevNull: devnull && kind(s0) === 'chardev' && s0.rdev === devnull.rdev });
let ended = false;
process.stdin.on('data', d => L({ ev: 'stdin.data', bytes: d.length }));
process.stdin.on('end', () => { ended = true; L({ ev: 'stdin.end', sinceStartMs: Date.now() - t0 }) });
process.stdin.on('close', () => L({ ev: 'stdin.close', sinceStartMs: Date.now() - t0 }));
process.stdin.on('error', e => L({ ev: 'stdin.error', code: e.code }));
setTimeout(() => L({ ev: 'stdin.2s', eofWithin2s: ended }), 2000);
for (const sg of ['SIGTERM', 'SIGHUP', 'SIGINT', 'SIGPIPE']) process.on(sg, () => L({ ev: 'signal', sg }));
let pp = process.ppid; setInterval(() => { if (process.ppid !== pp) { L({ ev: 'ppid.changed', from: pp, to: process.ppid }); pp = process.ppid } }, 50);
process.stdout.on('error', e => L({ ev: 'stdout.error', code: e.code }));
setInterval(() => { try { process.stdout.write('hb\n') } catch (e) { L({ ev: 'stdout.throw', code: e.code }) } }, 1000);
