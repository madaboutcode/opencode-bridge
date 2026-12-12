// Open a harness session by hand in an isolated Herdr pane (no launch token, no launch record). usage: node pane-open.mjs <claude|omp> <directory> <session-name> <grid-dir>
import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { launchCfg } from './launchcfg.mjs';
const [harness, dir, name, grid] = process.argv.slice(2);
process.env.E2E_HERDR_SESSION ??= 'e2e2';
const cfg = launchCfg(); fs.mkdirSync(dir, { recursive: true });
const q = (s) => `'${String(s).replace(/'/g, `'\\''`)}'`;
const env = { HOME: process.env.HOME, PATH: cfg.path, TERM: 'xterm-256color', LANG: 'en_US.UTF-8', USER: process.env.USER, LOGNAME: process.env.USER, SHELL: '/bin/zsh', E2E_GRID_DIR: grid, E2E_NAME: name, ...cfg.childEnv };
const script = path.join(path.dirname(new URL(import.meta.url).pathname), 'raw', `hand-${name}.sh`);
fs.writeFileSync(script, `#!/bin/sh\nexec env -i ${Object.entries(env).map(([k, v]) => `${k}=${q(v)}`).join(' ')} ${cfg.harnessArgv(harness, 'hand' + Date.now()).map(q).join(' ')}\n`, { mode: 0o700 });
const h = (...a) => JSON.parse(execFileSync('herdr', ['--session', 'e2e2', ...a], { encoding: 'utf8' }) || '{}').result;
const ws = h('workspace', 'list').workspaces;
const pane = h('tab', 'create', '--workspace', ws[0].workspace_id, '--cwd', dir, '--label', name, '--no-focus').root_pane.pane_id;
execFileSync('herdr', ['--session', 'e2e2', 'pane', 'run', pane, `exec ${q(script)}`]);
console.log(JSON.stringify({ pane }));
