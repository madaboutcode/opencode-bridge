// Launch configuration for the stand-in: what a launched session runs and which env it gets.
import path from 'node:path';
import fs from 'node:fs';
import os from 'node:os';
import { fileURLToPath } from 'node:url';
const here = path.dirname(fileURLToPath(import.meta.url));
export function launchCfg(env = process.env) {
  const node = env.E2E_NODE ?? process.execPath;
  let OMP_SESSIONS = null;
  const ompSessions = () => (OMP_SESSIONS ??= '/tmp/e2e2-omp-sessions');
  return {
    path: [path.dirname(node), path.join(env.HOME, '.local/bin'), '/opt/homebrew/bin', '/usr/bin', '/bin'].join(':'),
    childEnv: {
      E2E_NODE: node, E2E_INBOX: path.join(here, 'inbox.mjs'), E2E_OPS: path.join(here, 'ops.mjs'), E2E_LAUNCHCFG: path.join(here, "launchcfg.mjs"), E2E_TOOLS: path.join(here, "tools.mjs"),
      E2E_EVIDENCE: path.join(here, 'raw', 'inbox.jsonl'), E2E_OPS_LOG: path.join(here, 'raw', 'ops.jsonl'), E2E_OMP_LOG: path.join(here, 'raw', 'omp-adapter.jsonl'),
      E2E_OMP_MODE_FILE: env.E2E_OMP_MODE_FILE ?? '/tmp/e2e2-omp-mode.txt', E2E_HERDR_SESSION: env.E2E_HERDR_SESSION ?? '',
    },
    harnessArgv: (harness, token) => harness === 'claude'
      ? ['claude', '--model', 'claude-haiku-5-5', '--plugin-dir', path.join(here, 'claude-plugin'), '--tools', 'Read', '--no-chrome']
      : ['omp', '--no-extensions', '--no-skills', '--no-rules', '--no-lsp', '--no-pty', '--no-title', '--session-dir', path.join(ompSessions(), token), '--model', 'openai-codex/gpt-6-sol', '--smol', 'openai-codex/gpt-6-sol', '--thinking', 'low', '--auto-approve', '-e', path.join(here, 'omp-ext.ts')],
  };
}
