import type { Register } from 'claude-code'
export const register: Register = on => {
  on('session.start', async ($, e, next) => {
    const r = await next(e)
    const dir = await $.session.cwd()
    const stream = $.process.spawn({ argv: ['env', '-u', 'NODE_OPTIONS', 'node', `${dir}/../../stdin-helper.mjs`, `${dir}/stdin-log.jsonl`] })
    void (async () => { try { for await (const ch of stream) { void ch } } catch (err) { await $.fs.write(`${dir}/mod-err.json`, String(err)) } })()
    return r
  })
}
