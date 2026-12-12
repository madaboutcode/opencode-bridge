import type { Register } from 'claude-code'
export const register: Register = on => {
  on('session.start', async ($, e, next) => {
    const r = await next(e)
    const dir = await $.session.cwd()
    const sid = await $.session.id()
    const log = (o: any) => $.fs.write(`${dir}/mod-${Date.now()}-${Math.random().toString(36).slice(2, 5)}.json`, JSON.stringify(o))
    await log({ ev: 'session.start', sid, event: e })
    const stream = $.process.spawn({ argv: ['env', '-u', 'NODE_OPTIONS', 'node', `${dir}/../../id-helper.mjs`, `${dir}/helper-id.jsonl`, sid] })
    void (async () => { try { for await (const ch of stream) await log({ ev: 'helper.chunk', ch: JSON.stringify(ch).slice(0, 300) }) } catch (err) { await log({ ev: 'helper.err', err: String(err) }) } })()
    let c: any
    try { c = await $.mcp.connect('idstub') } catch (err) { c = { err: String(err) } }
    await log({ ev: 'mcp.connect', c })
    return r
  })
}
// reload touch 1791475970
