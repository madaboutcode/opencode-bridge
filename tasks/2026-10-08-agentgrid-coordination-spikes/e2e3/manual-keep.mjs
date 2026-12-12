// Start a harness session in a tmux session (the "human opened it" path). usage:
//   node manual.mjs <claude|omp> <tmux-name> <directory> <session-name> <grid-dir> [brief-file]
import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { launchCfg } from './launchcfg.mjs';
const [harness, tname, dir, name, grid, briefFile] = process.argv.slice(2);
process.env.E2E_HERDR_SESSION ??= 'e2e3';
const cfg = launchCfg();
fs.mkdirSync(dir, { recursive: true });
const env = { HOME: process.env.HOME, PATH: cfg.path, TERM: 'xterm-256color', LANG: 'en_US.UTF-8', USER: process.env.USER, LOGNAME: process.env.USER, SHELL: '/bin/zsh', E2E_GRID_DIR: grid, AGENTGRID_GRID_DIR: grid, E2E_NAME: name, ...cfg.childEnv };
const q = (s) => `'${String(s).replace(/'/g, `'\\''`)}'`;
const argv = cfg.harnessArgv(harness, 'manual' + Date.now());
const tail = briefFile ? ` "$(cat ${q(briefFile)})"` : '';
const cmd = `env -i ${Object.entries(env).map(([k, v]) => `${k}=${q(v)}`).join(' ')} ${argv.map(q).join(' ')}${tail}`;
execFileSync('tmux', ['new-session', '-d', '-s', tname, '-x', '170', '-y', '50', '-c', dir, `/bin/sh -c ${q(cmd + '; echo CLAUDE_EXITED $?; sleep 600')}`]);
console.log('started', tname);
