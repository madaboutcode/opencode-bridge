// Helper CLI for the omp-control probe. Usage: node ctl.mjs <scratch> <cmd> [args]
import {spawnSync} from 'node:child_process';
import fs from 'node:fs';
import net from 'node:net';
import path from 'node:path';
const root = path.dirname(new URL(import.meta.url).pathname);
const evidence = path.join(root, 'evidence.jsonl');
export const rec = (kind, data = {}) => fs.appendFileSync(evidence, JSON.stringify({time:new Date().toISOString(), src:'driver', kind, ...data})+'\n');
export const sh = (args) => spawnSync('tmux', args, {encoding:'utf8', timeout:5000});
export const delay = ms => new Promise(r => setTimeout(r, ms));
export function ipc(socketPath, req) {
  return new Promise((resolve, reject) => {
    const c = net.createConnection(socketPath); let b = '';
    c.setTimeout(3000, () => { c.destroy(); reject(Error('ipc timeout')); });
    c.on('connect', () => c.write(JSON.stringify(req)+'\n'));
    c.on('data', d => b += d); c.on('end', () => { try { const r = JSON.parse(b); rec('ack', {req, reply:r}); resolve(r); } catch (e) { reject(e); } });
    c.on('error', reject);
  });
}
export function type(session, text) { sh(['send-keys','-t',session,'-l',text]); sh(['send-keys','-t',session,'Enter']); rec('typed',{session,text}); }
export function pane(session) { return sh(['capture-pane','-p','-t',session]).stdout; }
export function extLog(logPath) { try { return fs.readFileSync(logPath,'utf8').trim().split('\n').filter(Boolean).map(l=>JSON.parse(l)); } catch { return []; } }
export async function until(fn, ms = 20000) { const end = Date.now()+ms; while (Date.now() < end) { const v = fn(); if (v) return v; await delay(200); } throw Error('timeout'); }
