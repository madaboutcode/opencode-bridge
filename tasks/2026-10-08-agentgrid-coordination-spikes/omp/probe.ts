// Test-only extension; explicitly loaded into disposable RPC sessions.
import net from 'node:net';
const observedChildren = new Map<string, any>(); // Deliberate test-only cross-session observations.
export default function(pi: any) {
  const z = pi.zod;
  let context: any, server: any;
  const active = new Map<string, any>();
  let observation = new Date().toISOString();
  const emit = (kind: string, data: any = {}) => console.error(JSON.stringify({probe:true, time:new Date().toISOString(), kind, ...data}));
  const identity = (ctx = context) => ({sessionId:ctx?.sessionManager.getSessionId(), cwd:ctx?.cwd, agent:ctx?.agent});
  const status = () => ({...identity(), observation, idle:context?.isIdle(), active:[...active.values()],nativeChildren:[...observedChildren.values()]});
  pi.on('user_bash', (_event: any, ctx: any) => {
    context=ctx; observation=new Date().toISOString();
    active.set('rpc-user-bash',{toolCallId:'rpc-user-bash',toolName:'bash',source:'user_bash hook; completion not automatically observed'});
    emit('user_bash_begin',status());
  });
  pi.registerCommand('spike-clear-observation',{description:'Clear test-only user bash observation after parent verifies completion',handler:async (_args: any,ctx: any)=>{context=ctx;active.delete('rpc-user-bash');observation=new Date().toISOString();emit('parent_verified_bash_end',status());}});
  const open = () => {
    if (server || context?.agent.kind !== 'main') return;
    server = net.createServer(socket => {
      socket.setTimeout(2000, () => socket.destroy());
      let buffer = '';
      socket.on('data', chunk => {
        buffer += chunk.toString();
        if (buffer.length > 4096) return socket.destroy();
        if (!buffer.includes('\n')) return;
        try {
          const request = JSON.parse(buffer.split('\n')[0]);
          if (request.op === 'message') pi.sendMessage({customType:'spike-ipc', content:`[spike peer ${request.id}] ${request.text}`, display:false, attribution:'agent'}, {deliverAs:'nextTurn', triggerTurn:false});
          const reply = {id:request.id, receivedAt:new Date().toISOString(), status:status()};
          emit('ipc_receipt', reply);
          socket.end(JSON.stringify(reply)+'\n');
        } catch { socket.end(JSON.stringify({error:'probe_request_failed'})+'\n'); }
      });
    });
    server.on('error', e => emit('socket_error',{code:e.code}));
    server.listen(process.env.OMP_SPIKE_SOCKET, () => emit('listening',status()));
  };
  for (const kind of ['session_start','session_switch','session_shutdown','agent_start','agent_end','tool_execution_start','tool_execution_end']) {
    pi.on(kind, (event: any, ctx: any) => {
      context = ctx; observation = new Date().toISOString();
      if (kind === 'tool_execution_start') active.set(event.toolCallId,{toolCallId:event.toolCallId, toolName:event.toolName});
      if (kind === 'tool_execution_end') active.delete(event.toolCallId);
      if (ctx.agent.kind === 'sub') observedChildren.set(ctx.sessionManager.getSessionId(),{...identity(ctx),observation,latestEvent:kind,active:[...active.values()]});
      emit(kind,{...identity(ctx), toolName:event.toolName, toolCallId:event.toolCallId, reason:event.reason, status:status()});
      if (kind === 'session_start' || kind === 'session_switch') open();
      if (kind === 'session_shutdown' && server) {server.close(); server=undefined;}
    });
  }
  pi.on('before_subagent_spawn', (event: any) => {
    emit('before_subagent_spawn',{agent:event.agent, invocationKind:event.invocationKind});
    return {model:process.env.OMP_SPIKE_MODEL};
  });
  pi.on('tool_call',(event: any,ctx: any)=>{if(ctx.agent.kind==='sub'&&!['bash','yield'].includes(event.toolName))return {block:true,reason:'Disposable spike child may only run bounded Bash and finish with yield'};});
  // Delegation retains installed native implementation; no mocked execution.
  for (const name of ['bash','task']) pi.registerTool({
    name, label:name, description:name === 'bash' ? 'Run a harmless bounded shell command.' : 'Run a native bounded subagent task.',
    parameters:z.object(name === 'bash' ? {command:z.string(), timeout:z.number().optional()} : {agent:z.string().optional(), context:z.string().optional(), tasks:z.array(z.object({agent:z.string().optional(), task:z.string(), description:z.string().optional()}))}),
    async execute(id: string, params: any, signal: any, update: any, ctx: any) {
      emit('native_delegate',{...identity(ctx),name,id,invokeAvailable:typeof ctx.invokeTool === 'function'});
      if (!ctx.invokeTool) throw Error('Native delegation unavailable');
      return await ctx.invokeTool(params,{signal,onUpdate:update});
    },
    onSession(event: any, ctx: any) {emit('tool_session',{name,reason:event.reason,...identity(ctx)});}
  });
  pi.registerTool({name:'spike_wait',label:'Spike wait',description:'Wait at most 12 seconds, then return. No files or network.',parameters:z.object({seconds:z.number()}),
    async execute(id: string, params: any, signal: any) {
      emit('wait_begin',{id});
      await new Promise<void>(resolve => {const timer=setTimeout(resolve, Math.min(12,Math.max(0,params.seconds))*1000); signal?.addEventListener('abort',()=>{clearTimeout(timer);emit('wait_abort',{id});resolve();},{once:true});});
      emit('wait_end',{id}); return {content:[{type:'text',text:'bounded wait finished'}]};
    }
  });
}
