// Test-only extension (spawn/stream, reload, whoami tool) for interactive OMP.
import net from 'node:net';
import fs from 'node:fs';
import {spawn} from 'node:child_process';
import readline from 'node:readline';
const VERSION = fs.readFileSync(process.env.OMP_CTL_VERSION_FILE!, 'utf8').trim();
const LOAD_ID = Math.random().toString(36).slice(2, 8);
const L = process.env.OMP_CTL_LOG!;
const log = (kind: string, d: any = {}) => fs.appendFileSync(L, JSON.stringify({time:new Date().toISOString(), src:'ext2', kind, version:VERSION, loadId:LOAD_ID, pid:process.pid, ...d})+'\n');
log('module_load', {inheritedEnvKeys:Object.keys(process.env).filter(k=>/^(NODE_|BUN_|OMP_|PI_)/.test(k))});
export default function(pi: any) {
  let context: any, child: any;
  const active = new Map<string, any>();
  const status = () => ({sessionId:context?.sessionManager.getSessionId(), idle:context?.isIdle(), active:[...active.values()].map(a=>a.toolName)});
  const spawnChild = (why: string) => {
    const nodeBin = process.env.OMP_CTL_NODE!;
    const cleanEnv = {PATH:'/usr/bin:/bin', HOME:process.env.HOME!};
    child = spawn(nodeBin, [process.env.OMP_CTL_HELPER!, process.env.OMP_CTL_HELPER_SOCK!, L], {env:cleanEnv, stdio:['pipe','pipe','ignore']});
    log('child_spawned', {why, childPid:child.pid, sessionId:status().sessionId});
    const mine = child;
    readline.createInterface({input:child.stdout}).on('line', line => {
      const recvAt = Date.now(); const m = JSON.parse(line);
      const before = status();
      pi.sendMessage({customType:'ctl-ipc', content:`[ctl-ipc H${m.n}] helper delivery`, display:true, attribution:'agent'}, {deliverAs:'nextTurn', triggerTurn:false});
      log('child_line', {m, recvAt, latencyMs:recvAt-m.sentAt, before});
      const ackAt = Date.now();
      if (mine.stdin.writable) mine.stdin.write(JSON.stringify({op:'ack', n:m.n, extSentAt:ackAt, status:before})+'\n');
    });
    child.on('exit', (code: any, sig: any) => log('child_exit', {childPid:mine.pid, code, sig}));
    child.stdin.on('error', (e: any) => log('child_stdin_error', {code:e.code}));
  };
  for (const kind of ['session_start','session_switch','session_shutdown','agent_start','agent_end','tool_execution_start','tool_execution_end','session_before_switch']) {
    pi.on(kind, (event: any, ctx: any) => {
      context = ctx;
      if (kind === 'tool_execution_start') active.set(event.toolCallId, {toolName:event.toolName});
      if (kind === 'tool_execution_end') active.delete(event.toolCallId);
      log(kind, {reason:event.reason, toolName:event.toolName, agentKind:ctx.agent?.kind, ...status()});
      if (kind === 'session_start' && ctx.agent?.kind === 'main') spawnChild('session_start');
    });
  }
  pi.registerCommand('ctl-reload', {description:'probe: ctx.reload()', handler: async (_a: any, ctx: any) => {
    context = ctx; log('reload_command_begin', {hasReload:typeof ctx.reload, ctxKeys:Object.keys(ctx).sort()});
    try { await ctx.reload(); log('reload_command_returned', status()); } catch (e: any) { log('reload_command_error', {error:String(e?.message ?? e)}); }
  }});
  pi.registerTool({name:'ctl_whoami', label:'whoami', description:'Report session id and process id of this tool call. No arguments.', parameters:pi.zod.object({}),
    async execute(id: string, _p: any, _s: any, _u: any, ctx: any) {
      const info = {toolCallId:id, sessionId:ctx.sessionManager.getSessionId(), pid:process.pid, ppid:process.ppid, cwd:ctx.cwd};
      log('whoami', info);
      return {content:[{type:'text', text:JSON.stringify(info)}]};
    }});
}
