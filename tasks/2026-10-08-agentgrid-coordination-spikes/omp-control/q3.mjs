// F15: busy enqueue A, extension abort, then B. Usage: node q3.mjs <session> <socket> <tag> <deliverAsForA>
import path from 'node:path';
import {rec, ipc, type, extLog, until, delay} from './ctl.mjs';
const [session, socket, tag, aMode] = process.argv.slice(2);
const logPath = path.join(path.dirname(new URL(import.meta.url).pathname), 'evidence.jsonl');
const t0 = new Date().toISOString();
const ext = (kind, pred=()=>true) => extLog(logPath).find(e=>e.src==='ext'&&e.time>=t0&&e.kind===kind&&pred(e));
type(session, `Call bash exactly once with command="sleep 30; echo ${tag}_FIN" and timeout=40. Then reply DONE.`);
await until(()=>ext('tool_execution_start',e=>e.toolName==='bash'), 60000);
await delay(1000);
const a = await ipc(socket, {op:'send', id:`${tag}A`, text:`Peer note ${tag}A (queued while busy).`, deliverAs:aMode, triggerTurn:false});
const abort = await ipc(socket, {op:'abort', id:`${tag}-abort`});
await delay(1500);
const t1 = new Date().toISOString();
const turnsAfterAbort = extLog(logPath).filter(e=>e.src==='ext'&&e.time>abort.at&&e.kind==='agent_start').length;
const b = await ipc(socket, {op:'send', id:`${tag}B`, text:`Peer note ${tag}B (sent after abort). Reply only with the ctl-ipc IDs you can see, in the order they appear.`, deliverAs:'nextTurn', triggerTurn:true});
await delay(9000);
const ev = extLog(logPath).filter(e=>e.src==='ext'&&e.time>=t1);
rec('q3_result',{tag, aMode, aSendBefore:a.before.idle, aAfter:{idle:a.after.idle,hasPending:a.after.hasPending}, abortAfter:{idle:abort.after.idle,hasPending:abort.after.hasPending}, agentStartsBetweenAbortAndB:turnsAfterAbort, bSendBefore:{idle:b.before.idle,hasPending:b.before.hasPending},
  contextAtNextTurn:ev.filter(e=>e.kind==='context').map(e=>e.ctlMessages?.map(m=>m.t.slice(0,16))), assistantReplies:ev.filter(e=>e.kind==='message_end'&&e.role==='assistant').map(e=>e.text), sleepFinished: !!extLog(logPath).find(e=>e.time>=t0&&JSON.stringify(e).includes(tag+'_FIN')&&e.kind==='message_end'&&e.role==='toolResult')});
