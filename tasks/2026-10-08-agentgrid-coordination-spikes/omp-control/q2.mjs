// F13: idle sends with different options. Usage: node q2.mjs <session> <socket>
import path from 'node:path';
import {rec, ipc, type, extLog, delay} from './ctl.mjs';
const [session, socket] = process.argv.slice(2);
const logPath = path.join(path.dirname(new URL(import.meta.url).pathname), 'evidence.jsonl');
const variants = [
  {id:'F13A', deliverAs:'nextTurn', triggerTurn:false},
  {id:'F13B', deliverAs:'nextTurn', triggerTurn:true},
  {id:'F13C', triggerTurn:true},
  {id:'F13D', triggerTurn:false},
];
for (const v of variants) {
  const t = new Date().toISOString();
  const ack = await ipc(socket, {op:'send', text:`Peer note ${v.id}. Reply only with the ctl-ipc IDs you can see.`, ...v});
  await delay(8000);
  const ev = extLog(logPath).filter(e=>e.src==='ext'&&e.time>=t);
  const started = ev.find(e=>e.kind==='agent_start');
  const reply = ev.filter(e=>e.kind==='message_end'&&e.role==='assistant').map(e=>e.text);
  const ctxHit = ev.filter(e=>e.kind==='context'&&e.ctlMessages?.length).map(e=>e.ctlMessages.map(m=>m.t.slice(0,30)));
  rec('q2_variant',{variant:v, sendRet:ack.result, turnStartedWithin8s:!!started, agentStartAt:started?.time, assistantReplies:reply, ctxSeen:ctxHit, idleAfter:ack.after?.idle});
  if (v.id==='F13A') { // does the held message reach the model at the next user turn?
    const t2 = new Date().toISOString();
    type(session, 'Reply only with the ctl-ipc IDs you can see in context.');
    await delay(9000);
    const ev2 = extLog(logPath).filter(e=>e.src==='ext'&&e.time>=t2);
    rec('q2_A_followup',{assistantReplies:ev2.filter(e=>e.kind==='message_end'&&e.role==='assistant').map(e=>e.text), ctxSeen:ev2.filter(e=>e.kind==='context').map(e=>e.ctlMessages?.map(m=>m.t.slice(0,30)))});
  }
}
