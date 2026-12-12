import {spawn,spawnSync} from 'node:child_process';
import fs from 'node:fs';
import net from 'node:net';
import path from 'node:path';
const root=path.dirname(new URL(import.meta.url).pathname);
const scratch=process.argv[2];
if (!scratch?.startsWith('/tmp/omp-coord-')) throw Error('Pass explicitly created mktemp directory');
const model=process.env.OMP_SPIKE_SELECTION || 'openai-codex/gpt-6-sol';
const output=fs.createWriteStream(path.join(root,'evidence.jsonl'),{flags:'a'});
const log=(kind,data={})=>{const line=JSON.stringify({time:new Date().toISOString(),kind,...data});output.write(line+'\n');console.log(line);};
const delay=ms=>new Promise(r=>setTimeout(r,ms));
let seq=0;
const tracked=[];
const pick=(obj,keys)=>Object.fromEntries(keys.filter(k=>obj?.[k]!==undefined).map(k=>[k,obj[k]]));
function launch(label) {
 const socket=path.join(scratch,label+'.sock');
 const args=['--mode','rpc','--no-ui','--no-extensions','--no-skills','--no-rules','--no-lsp','--no-pty','--no-title','--session-dir',path.join(scratch,'sessions'), '--model',model,'--smol',model,'--thinking','minimal','--max-time','90s','--tools','bash,task','--auto-approve','--system-prompt','You are a disposable runtime probe. Follow the exact harmless brief. No file reads or writes, no network tools, no extra tasks. Reply briefly.', '-e',path.join(root,'probe.ts')];
 if(model.startsWith('openai-codex/'))args[args.indexOf('--thinking')+1]='low';
 const p=spawn('omp',args,{cwd:scratch,env:{...process.env,OMP_SPIKE_SOCKET:socket,OMP_SPIKE_MODEL:model},stdio:['pipe','pipe','pipe']});
 const state={p,label,socket,events:[],responses:new Map(),text:''};tracked.push(state);
 log('launch',{label,pid:p.pid,cwd:scratch,command:['omp',...args]});
 for (const [stream,source] of [[p.stdout,'rpc'],[p.stderr,'stderr']]) {let buffer='';stream.on('data',chunk=>{buffer+=chunk;let index;while((index=buffer.indexOf('\n'))>=0){const line=buffer.slice(0,index);buffer=buffer.slice(index+1);try {const e=JSON.parse(line); if(source==='stderr'&&e.probe){state.events.push(e);log('extension',{label,event:e});continue;} if(source==='rpc'){state.events.push(e);if(e.type==='response')state.responses.set(e.id,e);if(e.type==='message_end'&&e.message?.role==='assistant'){const text=(e.message.content??[]).filter(b=>b.type==='text').map(b=>b.text).join('');state.text=text;log('assistant',{label,text:text.slice(0,800)});} if(e.type==='message_update')continue;
 const safe=pick(e,['type','id','command','success','status','agentInvoked','isSettled','toolCallId','toolName','isError']);
 if(e.type==='message_end'&&e.message?.role==='assistant')safe.model=pick(e.message,['provider','model','stopReason']);
 if(e.type==='tool_execution_end')safe.result=e.result?.content?.filter(b=>b.type==='text').map(b=>b.text?.slice(0,1200));
 if(e.type==='response'&&e.command==='get_state') safe.data={...pick(e.data,['sessionId','sessionFile','isStreaming','isSettled','messageCount','hasPendingAsyncWork','queuedMessageCount']),model:pick(e.data?.model,['provider','id'])};
 else if(e.type==='response'&&e.command==='get_subagents')safe.data=e.data;
 else if(e.type==='response'&&e.command==='bash')safe.data=pick(e.data,['output','exitCode','cancelled','truncated']);
 else if(e.type==='response'&&['new_session','switch_session','open_session'].includes(e.command))safe.data=e.data;
 if(e.error)safe.error=typeof e.error==='string'?e.error.slice(0,500):pick(e.error,['message','provider','model','httpStatus','retryable']);
 if(e.type.startsWith('subagent_'))safe.payload=pick(e.payload,['id','agent','status','parentToolCallId','sessionFile']);
 log('rpc',{label,event:safe});}
 }catch {log('non_json',{label,source,text:line.replace(/\x1b\[[0-9;]*m/g,'').slice(0,300)});}}});}
 p.on('exit',(code,signal)=>log('exit',{label,pid:p.pid,code,signal}));return state;
}
async function until(fn,ms=10000){const end=Date.now()+ms;while(Date.now()<end){const value=fn();if(value)return value;await delay(100);}throw Error('bounded observation timeout');}
function send(s,type,data={}){const id=`${s.label}-${++seq}`;const frame={id,type,...data};log('send',{label:s.label,frame});s.p.stdin.write(JSON.stringify(frame)+'\n');return id;}
async function rpc(s,type,data={},ms=5000){const id=send(s,type,data);return until(()=>s.responses.get(id),ms);}
async function ipc(s,id,op='message'){const start=Date.now();return new Promise((resolve,reject)=>{const c=net.createConnection(s.socket);c.setTimeout(2000,()=>{c.destroy();reject(Error('IPC timeout'));});let b='';c.on('connect',()=>c.write(JSON.stringify({id,op,text:'Record receipt only; do not change the assignment.'})+'\n'));c.on('data',d=>b+=d);c.on('end',()=>{try{const reply=JSON.parse(b);log('ack',{label:s.label,latencyMs:Date.now()-start,reply});resolve(reply);}catch(e){reject(e);}});c.on('error',reject);});}
async function active(s,tool,brief){const at=s.events.length;send(s,'prompt',{message:brief});return until(()=>s.events.slice(at).find(e=>e.kind==='tool_execution_start'&&e.toolName===tool),25000);}
async function stop(s,signal='SIGTERM'){if(s.p.exitCode!==null||s.p.signalCode)return;s.p.kill(signal);await until(()=>s.p.exitCode!==null||s.p.signalCode,5000);}
function processes(s,known=[]) {
 const result=spawnSync('ps',['-axo','pid=,ppid=,stat=,args='],{encoding:'utf8',timeout:2000});
 const rows=result.stdout.trim().split('\n').map(line=>{const m=line.trim().match(/^(\d+)\s+(\d+)\s+(\S+)\s+(.+)$/);return m?{pid:Number(m[1]),ppid:Number(m[2]),stat:m[3],comm:m[4].slice(0,200)}:null;}).filter(Boolean);
 const ids=new Set([s.p.pid,...known]);let changed=true;while(changed){changed=false;for(const row of rows)if(ids.has(row.ppid)&&!ids.has(row.pid)){ids.add(row.pid);changed=true;}}
 const owned=rows.filter(r=>ids.has(r.pid));log('tracked_processes',{label:s.label,rootPid:s.p.pid,rows:owned});return owned;
}
async function direct() {
 const s=launch('direct');await until(()=>s.events.find(e=>e.kind==='listening'),12000);
 await rpc(s,'set_auto_retry',{enabled:false});await rpc(s,'set_cache_warming',{mode:'off'});
 const first=await rpc(s,'get_state');await ipc(s,'direct-idle');
 const at=s.events.length;const bash=send(s,'bash',{command:'echo OMP_SPIKE_CHILD=$$; sleep 12'});
 await until(()=>s.events.slice(at).find(e=>e.kind==='user_bash_begin'),5000);await delay(300);
 const children=processes(s).filter(r=>r.pid!==s.p.pid).map(r=>r.pid);
 await ipc(s,'direct-bash-busy');await rpc(s,'get_state');
 await rpc(s,'abort_bash');await until(()=>s.responses.get(bash),5000);processes(s,children);
 await rpc(s,'prompt',{message:'/spike-clear-observation'});await ipc(s,'direct-bash-ended','status');
 // Deterministic extension slash brief proves corrected local command ordering,
 // not model consumption of a corrected natural-language brief.
 await rpc(s,'abort');await rpc(s,'prompt',{message:'/spike-clear-observation'});await rpc(s,'get_state');
 await rpc(s,'new_session');await ipc(s,'direct-after-clear','status');await rpc(s,'get_state');
 await rpc(s,'switch_session',{sessionPath:first.data.sessionFile});await ipc(s,'direct-after-switch','status');await rpc(s,'get_state');
 const reload=send(s,'prompt',{message:'/reload'});await until(()=>s.events.find(e=>e.type==='prompt_result'&&e.id===reload),10000);await ipc(s,'direct-after-reload','status');await rpc(s,'get_state');
 const open=await rpc(s,'open_session',{sessionDir:path.join(scratch,'sessions')});await ipc(s,'direct-after-open','status');await rpc(s,'get_state');
 const grid=launch('separate-participant');await until(()=>grid.events.find(e=>e.kind==='listening'),12000);const g=await rpc(grid,'get_state');
 log('test_registry',{participants:[{pid:s.p.pid,sessionId:(await rpc(s,'get_state')).data.sessionId},{pid:grid.p.pid,sessionId:g.data.sessionId}],relationship:'independent OMP processes launched by probe parent; no production grid bus'});
 const begin=s.events.length;send(s,'bash',{command:'echo OMP_KILL_CHILD=$$; sleep 12'});await until(()=>s.events.slice(begin).find(e=>e.kind==='user_bash_begin'),5000);await delay(300);
 const killChildren=processes(s).filter(r=>r.pid!==s.p.pid).map(r=>r.pid);await ipc(s,'direct-before-kill','status');await stop(s,'SIGKILL');
 const residual=processes(s,killChildren);await ipc(grid,'separate-after-target-kill','status');
 try{await ipc(s,'direct-after-kill');}catch(e){log('disconnect',{label:s.label,error:e.message});}
 for(const row of residual)if(killChildren.includes(row.pid)&&!row.stat.startsWith('Z')){log('cleanup_owned_child',{pid:row.pid,signal:'SIGTERM'});try{process.kill(row.pid,'SIGTERM');}catch{}}
 await delay(300);processes(s,killChildren);await stop(grid);try{await ipc(grid,'separate-after-stop');}catch(e){log('disconnect',{label:grid.label,error:e.message});}
}
async function main(){
 const s=launch('main');await until(()=>s.events.find(e=>e.kind==='listening'),12000);
 await rpc(s,'set_auto_retry',{enabled:false}); await rpc(s,'set_cache_warming',{mode:'off'});
 await rpc(s,'get_state'); await ipc(s,'idle-1');
 await active(s,'spike_wait','Call spike_wait exactly once with seconds=12, then say DONE.');await ipc(s,'extension-wait-1');await rpc(s,'get_state');await rpc(s,'abort');await rpc(s,'get_state');
 const correction=send(s,'prompt',{message:'Corrected brief: use no tools. Reply exactly CORRECTED.'});await until(()=>s.events.find(e=>e.type==='prompt_result'&&e.id===correction),20000);await rpc(s,'get_state');
 await active(s,'bash','Call bash exactly once: command="echo OMP_SPIKE_CHILD=$$; sleep 12", timeout=15. Then say DONE.');await ipc(s,'bash-1');await rpc(s,'get_state');await rpc(s,'abort');await rpc(s,'get_state');
 await stop(s);try{await ipc(s,'after-exit');}catch(e){log('disconnect',{label:s.label,error:e.message});}
}
async function native() {
 const s=launch('native');await until(()=>s.events.find(e=>e.kind==='listening'),12000);await rpc(s,'set_auto_retry',{enabled:false});await rpc(s,'set_cache_warming',{mode:'off'});
 const brief='Call task exactly once with context="Disposable bounded shell wait, no file reads/writes or network" and tasks=[{"agent":"task","task":"Run only bash command echo OMP_NATIVE_CHILD=$$; sleep 37 with timeout 45, then reply NATIVE_DONE. No other tools, reads, writes, or delegation.","description":"Bounded native wait"}]. Wait for the child, then say DONE.';
 for (const control of ['abort']) {
  const at=s.events.length;send(s,'prompt',{message:brief});
  await until(()=>s.events.slice(at).find(e=>e.kind==='tool_execution_start'&&e.agent?.kind==='sub'&&e.toolName==='bash'),35000);
  await delay(200);await ipc(s,`native-${control}-busy`);await rpc(s,'get_subagents');await rpc(s,'get_state');
  await delay(3000);await ipc(s,'native-busy-3s');await rpc(s,'get_subagents');
  const before=processes(s);const children=before.filter(r=>r.pid!==s.p.pid).map(r=>r.pid);
  const marker=spawnSync('ps',['-axo','pid=,ppid=,stat=,args='],{encoding:'utf8'}).stdout.split('\n').filter(l=>/sleep 37/.test(l)&&!/grep/.test(l));
  log('marker_sleep37_rows',{rows:marker.map(l=>l.trim().slice(0,200))});
  log('about_to_kill',{pid:s.p.pid,signal:'SIGKILL',trackedChildren:children});
  s.p.kill('SIGKILL');await until(()=>s.p.exitCode!==null||s.p.signalCode,5000);
  log('killed',{pid:s.p.pid,code:s.p.exitCode,signal:s.p.signalCode});
  await delay(500);const after=processes(s,children);
  const alive=[];for(const pid of children){try{process.kill(pid,0);alive.push(pid);}catch{}}
  log('children_after_kill',{children,alive});
  const marker2=spawnSync('ps',['-axo','pid=,ppid=,stat=,args='],{encoding:'utf8'}).stdout.split('\n').filter(l=>/sleep 37/.test(l)&&!/grep/.test(l));
  log('marker_sleep37_rows_after',{rows:marker2.map(l=>l.trim().slice(0,200))});
  try{await ipc(s,'native-after-kill');}catch(e){log('disconnect',{label:s.label,error:e.message});}
  await delay(1500);processes(s,children);
  const alive2=[];for(const pid of children){try{process.kill(pid,0);alive2.push(pid);}catch{}}
  log('children_after_kill_2s',{children,alive:alive2});
  for(const pid of alive2){log('cleanup_owned_child',{pid,signal:'SIGTERM'});try{process.kill(pid,'SIGTERM');}catch{}}
 }
}
const deadline=setTimeout(()=>{log('deadline');for(const s of tracked)if(s.p.exitCode===null&&!s.p.signalCode)s.p.kill('SIGKILL');},150000);
try{await (process.argv[3]==='direct'?direct():process.argv[3]==='native'?native():main());}catch(e){log('probe_failure',{error:e.message});}finally{for(const s of tracked)try{await stop(s);}catch{if(s.p.exitCode===null&&!s.p.signalCode)s.p.kill('SIGKILL');}clearTimeout(deadline);output.end();}
