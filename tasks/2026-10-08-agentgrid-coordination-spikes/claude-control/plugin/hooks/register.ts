import type { Register } from 'claude-code'
let busy = false
let tools: string[] = []
let seq = 0
let dir = ''
async function ev($: any, kind: string, data: any = {}) {
  if (!dir) return
  const n = String(seq++).padStart(4, '0')
  await $.fs.write(`${dir}/ev-${n}.json`, JSON.stringify({ at: await $.clock.now(), kind, busy, tools: [...tools], ...data }))
}
export const register: Register = on => {
  let turnId = ''
  let seen = ''
  on('session.start', async ($, e, next) => {
    const r = await next(e)
    dir = await $.session.cwd()
    await ev($, 'session.start', { id: await $.session.id() })
    $.clock.every(100, () => {
      void (async () => {
        try {
          if (!(await $.fs.exists(`${dir}/control.json`))) return
          const raw = await $.fs.read(`${dir}/control.json`)
          if (raw === seen) return
          seen = raw
          const c = JSON.parse(raw)
          await ev($, 'control.received', { cid: c.id, action: c.action, requestedAt: c.at })
          if (c.action === 'status') await ev($, 'status', { cid: c.id, id: await $.session.id(), cwd: await $.session.cwd() })
          if (c.action === 'abort') {
            const t0 = await $.clock.now()
            try { await $.turn.abort({ turnId }); await ev($, 'abort.resolved', { cid: c.id, turnId, t0 }) }
            catch (err) { await ev($, 'abort.rejected', { cid: c.id, turnId, error: String(err) }) }
          }
          if (c.action === 'submit') {
            const t0 = await $.clock.now()
            try { await $.prompt.submit({ text: c.text }); await ev($, 'submit.resolved', { cid: c.id, t0 }) }
            catch (err) { await ev($, 'submit.rejected', { cid: c.id, error: String(err) }) }
          }
          if (c.action === 'fetch') {
            const t0 = await $.clock.now()
            try {
              const r = await $.http.fetch('http://probe/echo', { method: 'POST', body: JSON.stringify({ cid: c.id, t0 }), socketPath: c.socketPath })
              await ev($, 'fetch.resolved', { cid: c.id, t0, status: r.status, text: r.text })
            } catch (err) { await ev($, 'fetch.rejected', { cid: c.id, t0, error: String(err) }) }
          }
        } catch (err) { await ev($, 'poll.error', { error: String(err) }) }
      })()
    })
    return r
  })
  on('turn.start', async ($, e, next) => { if (!e.agentId) { busy = true; turnId = e.turnId } await ev($, 'turn.start', { turnId: e.turnId, agentId: e.agentId }); return next(e) })
  on('turn.complete', async ($, e, next) => { if (!e.agentId) busy = false; await ev($, 'turn.complete', { agentId: e.agentId }); return next(e) })
  on('tool.call', async ($, e, next) => {
    tools.push(String(e.tool)); await ev($, 'tool.start', { tool: e.tool })
    try { return await next(e) } finally { tools.splice(tools.indexOf(String(e.tool)), 1); await ev($, 'tool.end', { tool: e.tool }) }
  })
  on('prompt.submit', async ($, e, next) => { await ev($, 'prompt.submit', { origin: e.origin, text: String(e.text).slice(0, 80) }); return next(e) })
}
