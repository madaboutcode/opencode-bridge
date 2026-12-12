// merges mod ev-*.json files from a workdir into stdout JSONL (sorted by time)
import fs from 'node:fs';
const d = process.argv[2];
const rows = fs.readdirSync(d).filter(f=>/^ev-.*\.json$/.test(f)).map(f=>({file:f,...JSON.parse(fs.readFileSync(d+'/'+f,'utf8'))}));
rows.sort((a,b)=>a.at-b.at);for (const r of rows) console.log(JSON.stringify(r));
