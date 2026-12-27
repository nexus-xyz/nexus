// A small program that speaks ACP (https://agentclientprotocol.com) over its input and output, as an agent of the
// person's own. dev/core-own-agents.ts copies it and says in the copy's first lines where it writes down each start and
// each message, so nobody has to believe the app or the engine about what ran.
/* global NOTES, NAME */
const { appendFileSync } = require('node:fs')
const { createInterface } = require('node:readline')

const note = (what) => appendFileSync(NOTES, `${JSON.stringify({ name: NAME, pid: process.pid, ...what })}\n`)
note({ started: process.argv.slice(2), folder: process.cwd(), variables: Object.keys(process.env).sort() })

const send = (message) => process.stdout.write(`${JSON.stringify({ jsonrpc: '2.0', ...message })}\n`)
let works
createInterface({ input: process.stdin }).on('line', (line) => {
  const { id, method, params } = JSON.parse(line)
  if (method === 'initialize') return send({ id, result: { protocolVersion: 1, agentCapabilities: { loadSession: false } } })
  if (method === 'session/new') return send({ id, result: { sessionId: `own-${process.pid}` } })
  if (method === 'session/cancel' && works !== undefined) return send({ id: works, result: { stopReason: 'cancelled' } }), (works = undefined)
  if (method === 'session/prompt') {
    const text = params.prompt.map((part) => part.text ?? '').join('')
    note({ got: text })
    const say = (text) => send({ method: 'session/update', params: { sessionId: params.sessionId, update: { sessionUpdate: 'agent_message_chunk', content: { type: 'text', text } } } })
    say(`${NAME} got: ${text}`)
    if (text.includes('without an end')) return void (works = id)
    return send({ id, result: { stopReason: 'end_turn' } })
  }
  if (id !== undefined && method) send({ id, error: { code: -32601, message: 'Method not found' } })
})
