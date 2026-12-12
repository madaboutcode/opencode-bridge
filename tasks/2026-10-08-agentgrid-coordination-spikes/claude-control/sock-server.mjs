import http from 'node:http'; import fs from 'node:fs';
const [,, path, log] = process.argv;
try { fs.unlinkSync(path) } catch {}
const s = http.createServer((req, res) => { let b=''; req.on('data',c=>b+=c); req.on('end',()=>{ fs.appendFileSync(log, JSON.stringify({at:Date.now(), method:req.method, url:req.url, host:req.headers.host, body:b})+'\n'); res.end('echo:'+b); }); });
s.listen(path, () => fs.appendFileSync(log, JSON.stringify({at:Date.now(), listening:path})+'\n'));
