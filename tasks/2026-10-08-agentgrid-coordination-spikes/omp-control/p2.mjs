// Follow-up Q2: reload via extension command ctx.reload(). Usage: node p2.mjs <session> <scratch>
import fs from 'node:fs';
import path from 'node:path';
import {spawnSync} from 'node:child_process';
import {rec, type, extLog, delay, pane} from './ctl.mjs';
const [session, scratch] = process.argv.slice(2);
const logPath = path.join(path.dirname(new URL(import.meta.url).pathname), 'evidence.jsonl');
const alive = pid => spawnSync('ps',['-p',String(pid),'-o','pid=,stat='],{encoding:'utf8'}).stdout.trim() || 'gone';
const prev = extLog(logPath).filter(e=>e.kind==='child_spawned').pop();
rec('p2c_before',{childPid:prev.childPid, childState:alive(prev.childPid), sessionId:prev.sessionId, loadId:prev.loadId});
fs.writeFileSync(path.join(scratch,'version.txt'),'v2\n');
const t0 = new Date().toISOString();
type(session, process.argv[4] || '/ctl-reload');
await delay(6000);
const ev = extLog(logPath).filter(e=>e.time>=t0&&(e.src==='ext2'||e.src==='helper'));
rec('p2c_events',{seq:ev.map(e=>`${e.time.slice(11,23)} ${e.src}:${e.kind} ${e.version??''}/${e.loadId??''} ${e.sessionId?.slice(-6)??''} ${e.reason??''} childPid=${e.childPid??''} pid=${e.pid}`)});
const spawned = ev.filter(e=>e.kind==='child_spawned');
rec('p2c_after',{oldChild:{pid:prev.childPid,state:alive(prev.childPid)}, newChildren:spawned.map(e=>({pid:e.childPid,state:alive(e.childPid)})), pane:pane(session).split('\n').filter(l=>l.trim()).slice(-6)});
