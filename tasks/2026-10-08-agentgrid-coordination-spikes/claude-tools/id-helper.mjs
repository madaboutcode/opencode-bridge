// usage: node id-helper.mjs <outfile> <sessionIdFromMod>
import fs from 'node:fs'; import { snapshot } from './ident.mjs';
const [,, out, sid] = process.argv;
fs.appendFileSync(out, JSON.stringify({ at: Date.now(), ev: 'helper.snapshot', modSessionId: sid, ...snapshot() }) + '\n');
process.on('SIGTERM', () => { fs.appendFileSync(out, JSON.stringify({ at: Date.now(), ev: 'helper.SIGTERM', pid: process.pid }) + '\n'); process.exit(0) });
setInterval(() => {}, 1e6);
