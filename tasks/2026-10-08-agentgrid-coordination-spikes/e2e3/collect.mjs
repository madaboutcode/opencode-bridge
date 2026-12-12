// merge raw logs, adapter event files and driver notes into evidence.jsonl (idempotent: driver lines are kept, others rebuilt)
import fs from 'node:fs'; import path from 'node:path';
const here = path.dirname(new URL(import.meta.url).pathname);
const rows = [];
const evf = path.join(here, 'evidence.jsonl');
if (fs.existsSync(evf)) for (const l of fs.readFileSync(evf, 'utf8').split('\n')) { if (!l.trim()) continue; const o = JSON.parse(l); if (o.src === 'driver') rows.push(o); }
const jl = (f) => { for (const l of fs.readFileSync(f, 'utf8').split('\n')) if (l.trim()) { try { rows.push(JSON.parse(l)); } catch {} } };
for (const f of fs.readdirSync(path.join(here, 'raw'))) if (f.endsWith('.jsonl')) jl(path.join(here, 'raw', f));
const sd = path.join(here, 'scratch', 'cc1');
for (const f of fs.readdirSync(sd)) if (/^ev-.*\.json$/.test(f)) rows.push(JSON.parse(fs.readFileSync(path.join(sd, f), 'utf8')));
rows.sort((a, b) => String(a.time).localeCompare(String(b.time)));
fs.writeFileSync(evf, rows.map((r) => JSON.stringify(r)).join('\n') + '\n');
console.log(rows.length, 'lines');
