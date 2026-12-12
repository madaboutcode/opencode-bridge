// Usage: node launch.mjs <label>  -> starts a disposable interactive omp in tmux; prints JSON {session,socket,scratch,pid}
import {mkdtempSync} from 'node:fs';
import path from 'node:path';
import {rec, sh, delay, extLog, until, pane} from './ctl.mjs';
const root = path.dirname(new URL(import.meta.url).pathname);
const label = process.argv[2];
const model = 'openai-codex/gpt-6-sol';
const scratch = mkdtempSync('/tmp/omp-control-');
const session = `omp-control-${label}-${Date.now()%100000}`;
const socket = path.join(scratch, 'ctl.sock');
const logPath = path.join(root, 'evidence.jsonl');
const args = ['--no-extensions','--no-skills','--no-rules','--no-lsp','--no-pty','--no-title','--session-dir',path.join(scratch,'sessions'),'--model',model,'--smol',model,'--thinking','low','--tools','bash','--auto-approve','--system-prompt','You are a disposable runtime probe. Follow the exact harmless brief. No file reads or writes, no network. Reply very briefly. If a message tagged [ctl-ipc ID] appears in your context, begin your reply by listing every ctl-ipc ID you can see.','-e',path.join(root,'probe.ts')];
const cmd = ['env',`OMP_CTL_SOCKET=${socket}`,`OMP_CTL_LOG=${logPath}`,'omp',...args];
const r = sh(['new-session','-d','-s',session,'-x','180','-y','50','-c',scratch,...cmd]);
const panePid = Number(sh(['display-message','-p','-t',session,'#{pane_pid}']).stdout.trim());
rec('launch',{label,session,scratch,socket,panePid,argv:cmd,tmuxStatus:r.status,omp:'18.8.5'});
const t0 = new Date().toISOString();
try { await until(()=>extLog(logPath).find(e=>e.kind==='listening'&&e.time>=t0), 25000); } catch { rec('launch_no_listen',{pane:pane(session)}); }
await delay(1500);
console.log(JSON.stringify({session,socket,scratch,panePid}));
