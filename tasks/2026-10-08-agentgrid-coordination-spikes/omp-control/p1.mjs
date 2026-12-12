// Follow-up Q1: helper stream idle + busy. Usage: node p1.mjs <session> <helperSock>
import net from 'node:net';
import path from 'node:path';
import {rec, type, extLog, until, delay} from './ctl.mjs';
const [session, sock] = process.argv.slice(2);
const logPath = path.join(path.dirname(new URL(import.meta.url).pathname), 'evidence.jsonl');
const t0 = new Date().toISOString();
const push = n => new Promise((res, rej) => { const c = net.createConnection(sock); c.on('connect', () => c.write(JSON.stringify({n})+'\n')); c.on('data', () => { c.end(); res(); }); c.on('error', rej); });
for (const n of [1,2,3]) { await push(n); rec('p1_pushed',{n,phase:'idle',at:Date.now()}); await delay(1000); }
type(session, 'Call bash exactly once with command="sleep 25; echo P1_FIN" and timeout=40. Then reply DONE.');
await until(()=>extLog(logPath).find(e=>e.src==='ext2'&&e.time>=t0&&e.kind==='tool_execution_start'&&e.toolName==='bash'), 60000);
await delay(1500);
for (const n of [11,12,13]) { await push(n); rec('p1_pushed',{n,phase:'busy',at:Date.now()}); await delay(2000); }
await until(()=>extLog(logPath).find(e=>e.src==='ext2'&&e.time>=t0&&e.kind==='tool_execution_end'), 40000);
await delay(1500);
const all = extLog(logPath).filter(e=>e.time>=t0);
rec('p1_summary',{lines:all.filter(e=>e.kind==='child_line').map(e=>({n:e.m.n,latencyMs:e.latencyMs,idleAtRx:e.before.idle,active:e.before.active})), acks:all.filter(e=>e.src==='helper'&&e.kind==='stdin_rx').map(e=>({n:e.m.n,latencyMs:e.latencyMs}))});
