import type { Register } from 'claude-code'
let busy = false
let seq = 0
let dir = ''
let nonce = ''
async function ev($: any, kind: string, data: any = {}) {
  if (!dir) return
  await $.fs.write(`${dir}/ev-${nonce}-${String(seq++).padStart(4, '0')}.json`, JSON.stringify({ at: await $.clock.now(), nonce, kind, busy, ...data }))
}
export const register: Register = on => {
  nonce = Math.random().toString(36).slice(2, 6)
  const myNonce = nonce
  const SOCK = '/tmp/claude-tools-rl/s.sock'
  on('turn.start', ($, e, next) => { if (!e.agentId) busy = true; return next(e) })
  on('turn.complete', ($, e, next) => { if (!e.agentId) busy = false; return next(e) })
  on('session.start', async ($, e, next) => {
    const r = await next(e)
    nonce = myNonce
    dir = await $.session.cwd()
    await ev($, 'session.start', { id: await $.session.id() })
    const stream = $.process.spawn({ argv: ['env', '-u', 'NODE_OPTIONS', 'node', `${dir}/../../ack-helper.mjs`, SOCK, `${dir}/helper-log.jsonl`] })
    void (async () => {
      try {
        for await (const chunk of stream) {
          if (!('text' in chunk)) { await ev($, 'helper.stream-end', { chunk }); continue }
          if (chunk.stream !== 'stdout') { await ev($, 'helper.stderr', { text: chunk.text.slice(0, 200) }); continue }
          for (const line of chunk.text.split('\n')) {
            if (!line.trim()) continue
            let m: any
            try { m = JSON.parse(line) } catch { continue }
            await ev($, 'msg.handler', { n: m.n })
            try {
              const resp = await $.http.fetch('http://helper/ack', { method: 'POST', body: JSON.stringify({ n: m.n }), socketPath: SOCK })
              await ev($, 'ack.resolved', { n: m.n, status: resp.status })
            } catch (err) { await ev($, 'ack.rejected', { n: m.n, error: String(err) }) }
          }
        }
      } catch (err) { await ev($, 'helper.loop-error', { error: String(err) }) }
    })()
    return r
  })
}
// reload-while-busy touch 1791476045
// busy2 touch 1791476104
// busy3 touch 1791476172
