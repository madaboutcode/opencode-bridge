import type { Register } from 'claude-code'

// Walking-skeleton Claude adapter: spawns the inbox stand-in, delivers with $.prompt.submit, acks with $.http.fetch.
const nonce = Math.random().toString(36).slice(2, 6)
let dir = ''
let seq = 0
let busy = false
let turnId = ''
let nativeId = ''
let started = false
let toolSeq = 0
const tools = new Map<number, string>()
const queued = new Set<string>()
let conn: { token: string; sock: string } | null = null

const obs = () => ({
  at: Date.now(),
  main: busy ? 'running' : 'idle',
  tools: [...tools.entries()].map(([id, name]) => ({ id: String(id), name, state: 'running' })),
  children: [],
  waiting: 'unknown',
})

async function ev($: any, kind: string, data: any = {}) {
  if (!dir) return
  try {
    await $.fs.write(`${dir}/ev-${nonce}-${String(seq++).padStart(5, '0')}.json`, JSON.stringify({ time: new Date().toISOString(), src: 'cc-adapter', nonce, kind, busy, ...data }))
  } catch {}
}

async function up($: any, c: { token: string; sock: string }, o: any) {
  return $.http.fetch('http://inbox/v1/adapter', { method: 'POST', headers: { 'agentgrid-adapter-token': c.token }, body: JSON.stringify(o), socketPath: c.sock })
}

async function checkIdentity($: any) {
  if (!conn) return
  const id = await $.session.id()
  if (id !== nativeId) {
    const old = nativeId
    nativeId = id
    await ev($, 'identity.changed', { from: old, to: id })
    try { await up($, conn, { t: 'identity', native_id: id, cwd: await $.session.cwd() }) } catch (err) { await ev($, 'identity.up-failed', { error: String(err) }) }
  }
}

async function handle($: any, c: { token: string; sock: string }, m: any) {
  if (m.t === 'deliver') {
    const t0 = Date.now()
    const before = obs()
    queued.add(m.msg_id)
    try {
      // not awaited: the promise resolves when the prompt's turn starts, not when it is queued (F48)
      void $.prompt.submit({ text: m.rendered }).then(
        () => { queued.delete(m.msg_id); return ev($, 'submit.resolved', { msg_id: m.msg_id, after_ms: Date.now() - t0 }) },
        (err: any) => ev($, 'submit.rejected', { msg_id: m.msg_id, error: String(err) }),
      )
    } catch (err) {
      await up($, c, { t: 'refuse', msg_id: m.msg_id, reason: 'submit-failed' })
      return
    }
    await ev($, 'deliver', { msg_id: m.msg_id, busy_at_deliver: before.main, tools: before.tools.map(t => t.name) })
    await up($, c, { t: 'ack', msg_id: m.msg_id, observation: before })
    await ev($, 'ack.sent', { msg_id: m.msg_id, ms: Date.now() - t0 })
  } else if (m.t === 'status') {
    await up($, c, { t: 'observation', req_id: m.req_id, observation: obs() })
  } else if (m.t === 'interrupt') {
    const before = obs()
    const queued_before = queued.size
    if (!busy || !turnId) {
      await up($, c, { t: 'interrupt-result', req_id: m.req_id, verdict: 'completed', note: 'nothing-running', main: 'idle', tools: [], children: [], queued_before })
      return
    }
    const t0 = Date.now()
    try {
      await $.turn.abort({ turnId })
      await ev($, 'abort.resolved', { turnId, ms: Date.now() - t0 })
      await up($, c, { t: 'interrupt-result', req_id: m.req_id, verdict: 'completed', main: 'idle', tools: before.tools.map(t => ({ ...t, state: 'running-background' })), children: [], queued_before })
    } catch (err) {
      await ev($, 'abort.rejected', { turnId, error: String(err) })
      await up($, c, { t: 'interrupt-result', req_id: m.req_id, verdict: 'failed', reason: String(err).slice(0, 120) })
    }
  }
}

async function runInbox($: any) {
  const grid = await $.env.get('E2E_GRID_DIR')
  const node = await $.env.get('E2E_NODE')
  const inbox = await $.env.get('E2E_INBOX')
  const name = (await $.env.get('E2E_NAME')) ?? 'cc'
  const delay = (await $.env.get('E2E_CLEANUP_DELAY_MS')) ?? '0'
  const logf = await $.env.get('E2E_EVIDENCE')
  const token = await $.env.get('AGENTGRID_LAUNCH_TOKEN')
  if (!grid || !node || !inbox) { await ev($, 'inbox.inert', { reason: 'missing env' }); return }
  const spawns: number[] = []
  for (;;) {
    const now = Date.now()
    while (spawns.length && now - spawns[0] > 60000) spawns.shift()
    if (spawns.length >= 4) { await ev($, 'inbox.inert', { reason: 'restart budget exhausted' }); return }
    spawns.push(now)
    const argv = ['env', '-i', `PATH=/usr/bin:/bin`, `HOME=${await $.env.get('HOME')}`, node, inbox, '--harness', 'claude', '--grid-dir', grid, '--name', name, '--cleanup-delay-ms', delay]
    if (logf) argv.push('--log', logf)
    if (token) argv.push('--launch-token', token)
    const stream = $.process.spawn({ argv })
    await ev($, 'inbox.spawn', { n: spawns.length })
    let carry = ''
    let mine: { token: string; sock: string } | null = null
    try {
      for await (const chunk of stream) {
        try {
          if (!('text' in chunk)) { await ev($, 'inbox.stream-end', { chunk }); continue }
          if (chunk.stream !== 'stdout') { await ev($, 'inbox.stderr', { text: chunk.text.slice(0, 200) }); continue }
          carry += chunk.text
          const lines = carry.split('\n')
          carry = lines.pop() ?? ''
          for (const line of lines) {
            if (!line.trim()) continue
            let m: any
            try { m = JSON.parse(line) } catch { await ev($, 'inbox.bad-line', { line: line.slice(0, 120) }); continue }
            if (m.t === 'hello') {
              mine = { token: m.adapter_token, sock: m.sock }
              conn = mine
              await ev($, 'inbox.hello', { id: m.id })
              nativeId = ''
              void checkIdentity($).catch(() => {})
              void up($, mine, { t: 'observation', observation: obs() }).then(r => ev($, 'obs.up', { status: r.status }), err => ev($, 'obs.up-failed', { error: String(err) }))
            } else if (mine) {
              void handle($, mine, m).catch(err => ev($, 'handle.error', { t: m.t, error: String(err) }))
            }
          }
        } catch (err) { await ev($, 'chunk.error', { error: String(err) }) }
      }
    } catch (err) { await ev($, 'inbox.loop-error', { error: String(err) }) }
    await ev($, 'inbox.exited')
    conn = null
    await $.clock.sleep(1000)
  }
}


export const register: Register = on => {
  on('session.start', async ($, e, next) => {
    const r = await next(e)
    dir = await $.session.cwd()
    await ev($, 'session.start', { event: e, id: await $.session.id() })
    if (!started) { started = true; void runInbox($).catch(err => ev($, 'runInbox.error', { error: String(err) })) }
    else void checkIdentity($).catch(() => {})
    return r
  })
  on('turn.start', async ($, e, next) => {
    if (!e.agentId) { busy = true; turnId = e.turnId }
    await ev($, 'turn.start', { turnId: e.turnId, agentId: e.agentId })
    void checkIdentity($).catch(() => {})
    return next(e)
  })
  on('turn.complete', async ($, e, next) => {
    if (!e.agentId) { busy = false; turnId = ''; tools.clear() }
    await ev($, 'turn.complete', { agentId: e.agentId })
    return next(e)
  })
  on('tool.call', async ($, e, next) => {
    const id = toolSeq++
    tools.set(id, String(e.tool))
    await ev($, 'tool.start', { tool: e.tool })
    try { return await next(e) } finally { tools.delete(id); await ev($, 'tool.end', { tool: e.tool }) }
  })
  on('prompt.submit', async ($, e, next) => {
    const mm = /msg=([A-Za-z0-9]+)\]/.exec(String(e.text))
    if (mm) queued.delete(mm[1])
    await ev($, 'prompt.submit', { origin: e.origin, turnId: e.turnId, msg: mm?.[1], text: String(e.text).slice(0, 60) })
    return next(e)
  })
}
