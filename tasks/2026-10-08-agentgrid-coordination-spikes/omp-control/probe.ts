// Test-only extension for interactive (TUI) OMP; explicitly loaded into a disposable tmux session.
import net from 'node:net';
import fs from 'node:fs';
export default function(pi: any) {
  let context: any, server: any;
  const log = (kind: string, data: any = {}) => fs.appendFileSync(process.env.OMP_CTL_LOG!, JSON.stringify({time:new Date().toISOString(), src:'ext', kind, ...data})+'\n');
  const active = new Map<string, any>();
  const status = () => ({sessionId:context?.sessionManager.getSessionId(), idle:context?.isIdle(), hasPending:context?.hasPendingMessages?.(), active:[...active.values()]});
  const open = () => {
    if (server || context?.agent?.kind !== 'main') return;
    server = net.createServer(socket => {
      let buffer = '';
      socket.on('data', async chunk => {
        buffer += chunk.toString();
        if (!buffer.includes('\n')) return;
        const request = JSON.parse(buffer.split('\n')[0]); buffer = '';
        const before = status();
        log('ipc_request', {request, before});
        let result: any = {};
        try {
          if (request.op === 'abort') { result.ret = String(await context.abort()); }
          else if (request.op === 'send') {
            const opts: any = {}; if (request.deliverAs) opts.deliverAs = request.deliverAs; if (request.triggerTurn !== undefined) opts.triggerTurn = request.triggerTurn;
            result.ret = String(await pi.sendMessage({customType:'ctl-ipc', content:`[ctl-ipc ${request.id}] ${request.text}`, display:true, attribution:'agent'}, opts));
            result.opts = opts;
          }
        } catch (e: any) { result.error = String(e?.message ?? e); }
        const reply = {id:request.id, at:new Date().toISOString(), result, before, after:status()};
        log('ipc_reply', reply);
        socket.end(JSON.stringify(reply)+'\n');
      });
    });
    server.listen(process.env.OMP_CTL_SOCKET, () => log('listening', status()));
  };
  for (const kind of ['session_start','session_switch','session_shutdown','agent_start','agent_end','turn_start','turn_end','tool_execution_start','tool_execution_end','message_start','message_end']) {
    pi.on(kind, (event: any, ctx: any) => {
      context = ctx;
      if (kind === 'tool_execution_start') active.set(event.toolCallId,{toolCallId:event.toolCallId, toolName:event.toolName});
      if (kind === 'tool_execution_end') active.delete(event.toolCallId);
      const m = event.message;
      const text = m ? (typeof m.content === 'string' ? m.content : (m.content??[]).filter((b:any)=>b.type==='text').map((b:any)=>b.text).join('')) : undefined;
      log(kind, {sessionId:ctx.sessionManager.getSessionId(), toolName:event.toolName, toolCallId:event.toolCallId, role:m?.role, customType:m?.customType, stopReason:m?.stopReason, text:text?.slice(0,300), isError:event.isError});
      if (kind === 'session_start' || kind === 'session_switch') open();
      if (kind === 'session_shutdown' && server) { server.close(); server = undefined; }
    });
  }
  pi.on('context', (event: any, ctx: any) => {
    context = ctx;
    const ms = (event.messages ?? []).map((m: any, i: number) => ({i, role:m.role, customType:m.customType, t:(typeof m.content==='string'?m.content:(m.content??[]).filter((b:any)=>b.type==='text').map((b:any)=>b.text).join('')).slice(0,120)}));
    log('context', {count:ms.length, ctlMessages:ms.filter((m:any)=>m.t.includes('ctl-ipc')||m.customType==='ctl-ipc'), lastRoles:ms.slice(-4).map((m:any)=>m.role)});
  });
}
