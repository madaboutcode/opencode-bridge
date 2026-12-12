// Test-only: registers two trivial tools and logs the runtime's active/all tool names.
import fs from 'node:fs';
export default function(pi: any) {
  const L = process.env.OMP_CTL_LOG!; const RUN = process.env.OMP_CTL_RUN;
  const log = (kind: string, d: any = {}) => fs.appendFileSync(L, JSON.stringify({time:new Date().toISOString(), src:'ext3', run:RUN, kind, ...d})+'\n');
  const names = (f: string) => { try { return pi[f]().map((t: any) => typeof t === 'string' ? t : t.name); } catch (e: any) { return 'ERR '+e.message; } };
  for (const name of ['ctl_one', 'ctl_two']) pi.registerTool({name, label:name, description:`Trivial test tool ${name}. Takes no arguments and returns the word ${name.toUpperCase()}_OK.`, parameters:pi.zod.object({}),
    async execute(id: string) { log('tool_executed', {name, id}); return {content:[{type:'text', text:name.toUpperCase()+'_OK'}]}; }});
  for (const k of ['session_start','agent_start','tool_execution_start']) pi.on(k, (e: any, ctx: any) => log(k, {toolName:e.toolName, active:names('getActiveTools'), all:names('getAllTools')}));
}
