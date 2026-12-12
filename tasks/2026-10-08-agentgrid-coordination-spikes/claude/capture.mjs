import fs from 'node:fs';
import path from 'node:path';
import {spawnSync} from 'node:child_process';
const root=path.dirname(new URL(import.meta.url).pathname);
const out=path.join(root,'diagnostic-evidence.jsonl');
const log=(event,data)=>fs.appendFileSync(out,JSON.stringify({at:new Date().toISOString(),event,...data})+'\n');
const scratch=['/tmp/agentgrid-claude-XR42EvsS','/tmp/agentgrid-claude-ADRoiDUr','/tmp/agentgrid-claude-q7p2Eja1','/tmp/agentgrid-claude-aKxhZ639','/tmp/agentgrid-claude-9bLQB09v'];
for(const cwd of scratch)for(const name of ['mod-start.json','clear-result.json','submit-requested.json','prompt-latest.json','control.json']){const file=path.join(cwd,name);if(fs.existsSync(file))log('scratch-snapshot',{cwd,name,data:JSON.parse(fs.readFileSync(file,'utf8'))});}
const pids=[61520,65420,68388,68821,70962,71424,73357,76262,76716,79483,79934];
for(const pid of pids){let present;try{process.kill(pid,0);present=true}catch{present=false}log('tracked-pid-final-check',{pid,present});}
for(const args of [['--version'],['plugin','validate',path.join(root,'plugin'),'--json']]){const r=spawnSync('claude',args,{cwd:scratch[0],timeout:15000,encoding:'utf8'});log('bounded-diagnostic',{args,status:r.status,error:r.error?.message,stdout:r.stdout,stderr:r.stderr});}
