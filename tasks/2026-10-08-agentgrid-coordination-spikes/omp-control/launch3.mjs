// Usage: node launch3.mjs <a|b|c> -> disposable interactive omp; asks model to list tools and call an extension tool.
import {mkdtempSync} from 'node:fs';
import path from 'node:path';
import {rec, sh, delay, extLog, pane, type} from './ctl.mjs';
const root = path.dirname(new URL(import.meta.url).pathname);
const mode = process.argv[2], run = `fu2-${mode}`;
const model = 'openai-codex/gpt-6-sol';
const scratch = mkdtempSync('/tmp/omp-control-');
const session = `omp-control-${run}-${Date.now()%100000}`;
const logPath = path.join(root, 'evidence.jsonl');
const brief = 'List the exact names of every tool you were given, verbatim, comma separated. Then call the tool ctl_one if you have it, else say NO_CTL_ONE.';
const base = ['--no-extensions','--no-skills','--no-rules','--no-lsp','--no-title','--session-dir',path.join(scratch,'sessions'),'--model',model,'--thinking','low','-e',path.join(root,'probe3.ts')];
let env = [`OMP_CTL_LOG=${logPath}`,`OMP_CTL_RUN=${run}`], args, prompt = true;
if (mode === 'a') args = [...base, '--auto-approve'];
if (mode === 'b') args = [...base, '--auto-approve', '--tools', 'bash'];
// c: ADR-0008 gives no argv; conservative reading = controlled env + correlation token + brief as initial prompt, no --tools, no --auto-approve.
if (mode === 'c') { args = [...base, brief]; prompt = false; env.push('AGENTGRID_LAUNCH_TOKEN=fu2-c-token'); }
const cmd = mode === 'c' ? ['env','-i',`HOME=${process.env.HOME}`,'PATH=/opt/homebrew/bin:/usr/bin:/bin:/usr/local/bin','TERM=xterm-256color',...env,'omp',...args] : ['env',...env,'omp',...args];
const r = sh(['new-session','-d','-s',session,'-x','180','-y','50','-c',scratch,...cmd]);
const panePid = Number(sh(['display-message','-p','-t',session,'#{pane_pid}']).stdout.trim());
rec('launch',{runLabel:run,session,scratch,panePid,argv:cmd,tmuxStatus:r.status,omp:'18.8.5'});
const t0 = new Date().toISOString();
await delay(8000);
if (prompt) type(session, brief);
await delay(40000);
const ev = extLog(logPath).filter(e=>e.run===run);
rec('fu2_result',{run, startup:ev.find(e=>e.kind==='session_start'), agentStartActive:ev.filter(e=>e.kind==='agent_start').map(e=>e.active), toolsExecuted:ev.filter(e=>e.kind==='tool_executed').map(e=>e.name), toolStarts:ev.filter(e=>e.kind==='tool_execution_start').map(e=>e.toolName), pane:pane(session).split('\n').filter(l=>l.trim()).slice(-12)});
console.log(JSON.stringify({session,panePid,scratch}));
