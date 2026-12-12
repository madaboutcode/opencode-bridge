// Minimal hand-rolled stdio MCP server (newline-delimited JSON-RPC) with one tool: mcp_echo.
import fs from 'node:fs';
import readline from 'node:readline';
const L = process.env.OMP_CTL_LOG || process.argv[2];
process.on('exit', c => L && fs.appendFileSync(L, JSON.stringify({time:new Date().toISOString(), src:'mcp', kind:'mcp_exit', c})+'\n'));
const log = (kind, d = {}) => L && fs.appendFileSync(L, JSON.stringify({time:new Date().toISOString(), src:'mcp', kind, pid:process.pid, ppid:process.ppid, ...d})+'\n');
log('mcp_start', {envKeysOmpLike:Object.keys(process.env).filter(k=>/^(OMP_|PI_)/.test(k)), cwd:process.cwd()});
const send = o => process.stdout.write(JSON.stringify(o)+'\n');
readline.createInterface({input:process.stdin}).on('line', line => {
  const m = JSON.parse(line); log('mcp_rx', {method:m.method, id:m.id});
  if (m.method === 'initialize') send({jsonrpc:'2.0', id:m.id, result:{protocolVersion:m.params?.protocolVersion ?? '2024-11-05', capabilities:{tools:{}}, serverInfo:{name:'ctl-stub', version:'0'}}});
  else if (m.method === 'tools/list') send({jsonrpc:'2.0', id:m.id, result:{tools:[{name:'mcp_echo', description:'Echo text back. Test-only.', inputSchema:{type:'object', properties:{text:{type:'string'}}, required:['text']}}]}});
  else if (m.method === 'tools/call') { log('mcp_call', {args:m.params?.arguments, meta:m.params?._meta}); send({jsonrpc:'2.0', id:m.id, result:{content:[{type:'text', text:'MCP_ECHO:'+m.params?.arguments?.text}]}}); }
  else if (m.id !== undefined) send({jsonrpc:'2.0', id:m.id, error:{code:-32601, message:'no'}});
});
