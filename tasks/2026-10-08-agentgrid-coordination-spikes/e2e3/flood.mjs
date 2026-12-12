// usage: node flood.mjs --grid-dir D --as ID --to NAME --interval-ms N --max N [--until-reload] [--text-prefix P] --out FILE
import { spawn } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
const A = {}; const argv = process.argv.slice(2);
for (let i = 0; i < argv.length; i++) if (argv[i].startsWith('--')) A[argv[i].slice(2)] = argv[i + 1]?.startsWith('--') || argv[i + 1] === undefined ? 'true' : argv[i + 1];
const here = path.dirname(new URL(import.meta.url).pathname);
const inboxLog = path.join(here, 'raw', 'inbox.jsonl');
const countListening = () => fs.readFileSync(inboxLog, 'utf8').split('\n').filter((l) => l.includes('"kind":"listening"') && l.includes('"harness":"claude"')).length;
const base = countListening();
const results = []; let running = 0; let n = 0; let stopAfter = null;
const fire = (i, text) => new Promise((resolve) => {
  const msgId = (A.tag ?? 'f') + String(i).padStart(4, '0');
  const t0 = Date.now(); running++;
  const p = spawn(process.execPath, [path.join(here, 'send.mjs'), '--grid-dir', A['grid-dir'], '--as', A.as, 'send', '--to', A.to, '--msg-id', msgId, '--text', text], { env: { PATH: process.env.PATH, HOME: process.env.HOME, E2E_EVIDENCE: A.out } });
  let b = ''; p.stdout.on('data', (d) => (b += d));
  p.on('exit', () => { running--; try { const o = JSON.parse(b); results.push({ i, msgId, t0, ms: o.ms, outcome: o.outcome, reason: o.reason ?? o.why, reread: o.reread }); } catch { results.push({ i, msgId, t0, outcome: 'driver-error' }); } resolve(); });
});
const jobs = [];
const iv = Number(A['interval-ms'] ?? 50), max = Number(A.max ?? 20);
if (A.burst) { // concurrent burst
  for (let i = 0; i < max; i++) jobs.push(fire(i, `${A['text-prefix'] ?? 'E2E burst'} n=${i}. Reply with just: ok`));
} else {
  const start = Date.now();
  for (; n < max; n++) {
    jobs.push(fire(n, `${A['text-prefix'] ?? 'E2E flood'} n=${n}. Reply with just: ok`));
    if (A['until-reload'] === 'true') {
      if (stopAfter === null && countListening() > base) stopAfter = Date.now() + 1500;
      if (stopAfter !== null && Date.now() > stopAfter) break;
    }
    await new Promise((r) => setTimeout(r, iv));
  }
}
await Promise.all(jobs);
fs.writeFileSync(A.out + '.summary.json', JSON.stringify(results));
const tally = {}; for (const r of results) tally[r.outcome + (r.reason ? ':' + r.reason : '')] = (tally[r.outcome + (r.reason ? ':' + r.reason : '')] ?? 0) + 1;
console.log(JSON.stringify({ sent: results.length, tally, ms_max: Math.max(...results.map((r) => r.ms ?? 0)) }));
