// Usage: node launch2.mjs <label> -> disposable interactive omp (probe2.ts + project .mcp.json stub) in tmux
import {mkdtempSync, writeFileSync} from 'node:fs';
import path from 'node:path';
import {rec, sh, delay, extLog, until, pane} from './ctl.mjs';
const root = path.dirname(new URL(import.meta.url).pathname);
const label = process.argv[2];
const model = 'openai-codex/gpt-6-sol';
const scratch = mkdtempSync('/tmp/omp-control-');
const session = `omp-control-${label}-${Date.now()%100000}`;
const logPath = path.join(root, 'evidence.jsonl');
const node = process.execPath;
import {mkdirSync} from 'node:fs'; mkdirSync(path.join(scratch,'.omp'));
writeFileSync(path.join(scratch,'version.txt'),'v1\n');
writeFileSync(path.join(scratch,'.omp','mcp.json'), JSON.stringify({mcpServers:{ctlstub:{command:node,args:[path.join(root,'mcp-stub.mjs')],env:{OMP_CTL_LOG:logPath}}}}));
const env = [`OMP_CTL_LOG=${logPath}`,`OMP_CTL_VERSION_FILE=${scratch}/version.txt`,`OMP_CTL_NODE=${node}`,`OMP_CTL_HELPER=${root}/helper.mjs`,`OMP_CTL_HELPER_SOCK=${scratch}/helper.sock`];
const args = ['--no-extensions','--no-skills','--no-rules','--no-lsp','--no-pty','--no-title','--session-dir',path.join(scratch,'sessions'),'--model',model,'--smol',model,'--thinking','low','--auto-approve','--system-prompt','You are a disposable runtime probe. Follow the exact harmless brief. No file reads or writes, no network. Reply very briefly. If a message tagged [ctl-ipc ID] appears in your context, begin your reply by listing every ctl-ipc ID you can see.','-e',path.join(root,'probe2.ts')];
const cmd = ['env',...env,'omp',...args];
const r = sh(['new-session','-d','-s',session,'-x','180','-y','50','-c',scratch,...cmd]);
const panePid = Number(sh(['display-message','-p','-t',session,'#{pane_pid}']).stdout.trim());
rec('launch',{runLabel:label,session,scratch,panePid,argv:cmd,tmuxStatus:r.status,omp:'18.8.5'});
const t0 = new Date().toISOString();
try { await until(()=>extLog(logPath).find(e=>e.kind==='child_spawned'&&e.time>=t0), 25000); } catch { rec('launch_no_spawn',{pane:pane(session)}); }
await delay(2000);
console.log(JSON.stringify({session,scratch,panePid,helperSock:`${scratch}/helper.sock`}));
