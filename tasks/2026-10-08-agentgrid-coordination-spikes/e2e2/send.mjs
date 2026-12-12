// Driver CLI over ops.mjs. usage:
//   node send.mjs --grid-dir D --as <id|name> list|send|status|interrupt|kill|launch [--to T] [--text T] [--msg-id X] [--harness H --directory P --brief B --name N]
import path from 'node:path';
import { createOps } from './ops.mjs';
import { launchCfg } from './launchcfg.mjs';
const argv = process.argv.slice(2);
const cmd = argv.find((a) => ['list', 'send', 'status', 'interrupt', 'kill', 'launch'].includes(a));
const A = {};
for (let i = 0; i < argv.length; i++) if (argv[i].startsWith('--')) A[argv[i].slice(2)] = argv[i + 1];
const GRID = A['grid-dir'] ?? process.env.E2E_GRID_DIR;
const here = path.dirname(new URL(import.meta.url).pathname);
const evidence = A.evidence ?? process.env.E2E_EVIDENCE ?? path.join(here, 'raw', 'send.jsonl');
let ops;
const me = () => (/^\d+\.\d+$/.test(A.as ?? '') ? A.as : ops.resolve(A.as ?? '').ok?.id ?? null);
ops = createOps({ grid: GRID, me, evidence, herdrSession: process.env.E2E_HERDR_SESSION });
const args = { to: A.to, text: A.text, msg_id: A['msg-id'], harness: A.harness, directory: A.directory, brief: A.brief, name: A.name };
const r = cmd === 'launch' ? await ops.launch(args, launchCfg()) : await ops[cmd](args);
console.log(JSON.stringify({ time: new Date().toISOString(), src: 'send', as: A.as, cmd, to: A.to, ...r }));
process.exit(0);
