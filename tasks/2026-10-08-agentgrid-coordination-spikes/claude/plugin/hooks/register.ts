import type { Register } from 'claude-code'
export const register: Register = on => {
  let busy = false
  let turnId = ''
  let tools: string[] = []
  let seen = ''
  on('session.start', async ($, e, next) => {
    const r = await next(e)
    const cwd = await $.session.cwd()
    await $.fs.write(`${cwd}/mod-start.json`, JSON.stringify({at: await $.clock.now(), id: await $.session.id(), cwd, event:e}))
    $.clock.every(200, () => {
      void (async () => {
        try {
          const raw = await $.fs.read(`${cwd}/control.json`)
          if (raw === seen) return
          seen = raw
          const c = JSON.parse(raw)
          await $.fs.write(`${cwd}/ack-${c.id}.json`, JSON.stringify({at:await $.clock.now(), id:c.id, busy, tools, session:await $.session.id(), cwd:await $.session.cwd(), agents:await $.agent.list()}))
          if (c.action === 'submit') {
            void $.prompt.submit({text:`External probe ${c.id}: reply EVENT_CONSUMED only; no tools.`})
            await $.fs.write(`${cwd}/submit-requested.json`,JSON.stringify({at:await $.clock.now(),id:c.id,busy}))
          }
          if (c.action === 'clear') {
            const before = {id:await $.session.id(),cwd:await $.session.cwd()}
            try {
              const result = await $.command.run({command:'clear'})
              await $.fs.write(`${cwd}/clear-result.json`,JSON.stringify({at:await $.clock.now(),before,after:{id:await $.session.id(),cwd:await $.session.cwd()},result}))
            } catch (err) {await $.fs.write(`${cwd}/clear-result.json`,JSON.stringify({at:await $.clock.now(),before,error:String(err)}))}
          }
          if (c.action === 'interrupt') { await $.turn.abort({turnId}); await $.prompt.submit({text:'Correction: reply CORRECTED only; do not run tools.'}) }
        } catch {}
      })()
    })
    return r
  })
  on('turn.start', ($,e,next) => { if (!e.agentId) {busy=true;turnId=e.turnId} return next(e) })
  on('turn.complete', ($,e,next) => {if (!e.agentId) busy=false; return next(e)})
  on('tool.call', async ($,e,next) => {tools.push(String(e.tool));try {return await next(e)} finally {tools.splice(tools.indexOf(String(e.tool)),1)}})
  on('prompt.submit', async ($,e,next) => {
    const cwd = await $.session.cwd()
    await $.fs.write(`${cwd}/prompt-latest.json`,JSON.stringify({at:await $.clock.now(),busy,origin:e.origin,text:e.text}))
    return next(e)
  })
}
