import {spawn, execFileSync} from 'node:child_process';
import fs from 'node:fs';
import {randomUUID} from 'node:crypto';
import path from 'node:path';
const root=path.dirname(new URL(import.meta.url).pathname), cwd=process.argv[2];
if (!cwd?.startsWith('/tmp/agentgrid-claude-')) throw Error('explicit disposable cwd required');
const evidence=path.join(root,'evidence.jsonl');
const log=(event,data={})=>fs.appendFileSync(evidence,JSON.stringify({at:new Date().toISOString(),event,...data})+'\n');
const args=['-p','--verbose','--input-format','stream-json','--output-format','stream-json','--replay-user-messages','--model','sonnet','--effort','low','--max-budget-usd','1','--setting-sources','','--strict-mcp-config','--mcp-config','{"mcpServers":{}}','--plugin-dir',path.join(root,'plugin'),'--tools','Bash','--allowedTools','Bash(sleep *)','--permission-prompts','none','--no-chrome','--disable-slash-commands'];
log('launch',{cwd,args});
const child=spawn('claude',args,{cwd,stdio:['pipe','pipe','pipe']});
log('tracked-process',{pid:child.pid});
let buffer='', session='', active=false, interrupted=false, results=0, modChecked=false;
const requests=new Map();
const send=x=>child.stdin.write(JSON.stringify(x)+'\n');
const prompt=text=>send({type:'user',message:{role:'user',content:text},session_id:session});
const request=(id,action)=>{const at=Date.now();fs.writeFileSync(path.join(cwd,'control.json'),JSON.stringify({id,action,at}));requests.set(id,at);log('external-file-request',{id,action});};
child.stdout.on('data',chunk=>{buffer+=chunk;let i;while((i=buffer.indexOf('\n'))>=0){const line=buffer.slice(0,i);buffer=buffer.slice(i+1);let e;try{e=JSON.parse(line)}catch{log('non-json',{text:line.slice(0,180)});continue}
 if(e.session_id)session=e.session_id;
 if(e.type==='system') log('system',{subtype:e.subtype,session,model:e.model,cwd:e.cwd,plugins:e.plugins});
 else if(e.type==='assistant'){for(const b of e.message?.content??[]) {if(b.type==='tool_use'){log('tool-use',{session,name:b.name,id:b.id,input:b.input});if(b.name==='Bash'&&!active){active=true;request('busy','status');setTimeout(()=>{send({type:'control_request',request_id:'interrupt-spike',request:{subtype:'interrupt'}});interrupted=true;log('interrupt-request',{session});},1800)}}else if(b.type==='text')log('assistant-text',{session,text:b.text.slice(0,500)});}}
 else if(e.type==='result'){log('result',{session,subtype:e.subtype,is_error:e.is_error,result:String(e.result??'').slice(0,500),duration_ms:e.duration_ms});results++;if(results===1){request('idle','status');setTimeout(()=>prompt('Correction: reply CORRECTED only. Do not run tools.'),600);}else {child.stdin.end();}}
 else if(e.type==='control_response')log('control-response',{response:e.response});
 else if(e.type==='user')log('user',{session,tool_result:e.message?.content?.filter?.(x=>x.type==='tool_result').map(x=>({id:x.tool_use_id,error:x.is_error,text:String(x.content).slice(0,300)})),replayed:typeof e.message?.content==='string'});
 else log('stream-event',{type:e.type,subtype:e.subtype});
}});
child.stderr.on('data',chunk=>{const s=String(chunk);log('stderr',{text:s.replace(/(?:sk-|Bearer\s+)\S+/g,'[REDACTED]').slice(0,800)});});
const poll=setInterval(()=>{if(!modChecked&&fs.existsSync(path.join(cwd,'mod-start.json'))){log('mod-start',{data:JSON.parse(fs.readFileSync(path.join(cwd,'mod-start.json'),'utf8'))});modChecked=true;}for(const [id,at]of requests){const f=path.join(cwd,`ack-${id}.json`);if(fs.existsSync(f)){log('external-ack',{id,elapsed_ms:Date.now()-at,data:JSON.parse(fs.readFileSync(f,'utf8'))});requests.delete(id);}}},200);
const deadline=setTimeout(()=>{log('deadline',{pid:child.pid,session,active,interrupted,results,modChecked});child.kill('SIGTERM');setTimeout(()=>{if(child.exitCode===null)child.kill('SIGKILL')},2000).unref();},75000);
child.on('exit',(code,signal)=>{clearInterval(poll);clearTimeout(deadline);log('exit',{pid:child.pid,code,signal,session,modChecked,unacknowledged:[...requests.keys()]});console.log(JSON.stringify({code,signal,session,modChecked,evidence}));});
prompt('Run exactly one synchronous Bash call: sleep 12. Set timeout to 20000 milliseconds, do not background it. Then reply DONE. Do nothing else.');
