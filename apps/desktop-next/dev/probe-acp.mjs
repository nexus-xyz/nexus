// A made-up agent of the person's own (a custom ACP profile) for `npm run org-switch:check` (./core-org-switch.ts). It
// speaks ACP over its standard input and output, as the engine expects of such a program, and calls no model. Its first
// message starts one long turn. In that turn it calls the Nexus tools the engine gave the session (`nexus_app` over
// HTTP: the shared-memory group) each time the check asks (`acp-probe-<n>` in its folder), until `acp-probe-end`. Each
// answer is a line of `acp-probes.jsonl` in its folder. The engine gives it a home and an environment of its own, so the
// folder is where it and the check meet.
import { randomUUID } from 'node:crypto'
import { appendFileSync, existsSync } from 'node:fs'
import { join } from 'node:path'
import { createInterface } from 'node:readline'

const send = (message) => process.stdout.write(`${JSON.stringify({ jsonrpc: '2.0', ...message })}\n`)
const wait = (ms) => new Promise((done) => setTimeout(done, ms))
const here = (name) => join(process.cwd(), name)
const note = (line) => appendFileSync(here('acp-probes.jsonl'), `${JSON.stringify(line)}\n`)

let session = ''
/** The MCP servers of `session/new`. */
let servers = []
/** The prompt that the long turn answers, until it ends. */
let turn

/** One JSON-RPC request to an HTTP MCP server: its HTTP status, and its result or error. */
async function call(server, method, params) {
  const headers = { 'content-type': 'application/json', accept: 'application/json, text/event-stream' }
  for (const { name, value } of server.headers ?? []) headers[name] = value
  const answer = await fetch(server.url, { method: 'POST', headers, body: JSON.stringify({ jsonrpc: '2.0', id: randomUUID(), method, params }) }).catch((error) => ({ status: 0, text: async () => String(error) }))
  const text = await answer.text()
  let json
  try {
    json = JSON.parse(text)
  } catch {}
  return { status: answer.status, said: JSON.stringify(json?.error ?? json?.result ?? text).slice(0, 300) }
}

/** What the tools answer now: the list of tools, and the session they say this is. */
async function probe(n) {
  const app = servers.find((server) => server.name === 'nexus_app')
  if (!app) return note({ n, error: `no nexus_app in ${JSON.stringify(servers.map((server) => server.name))}` })
  const list = await call(app, 'tools/list', {})
  const current = await call(app, 'tools/call', { name: 'do_app_action', arguments: { id: 'session.current' } })
  note({ n, list: list.status, current: current.status, said: current.said })
}

async function work(request) {
  send({ method: 'session/update', params: { sessionId: session, update: { sessionUpdate: 'agent_message_chunk', content: { type: 'text', text: 'Working with the tools.' } } } })
  await probe(0)
  for (let n = 1; !existsSync(here('acp-probe-end')) && turn === request; ) {
    if (!existsSync(here(`acp-probe-${n}`))) {
      await wait(100)
      continue
    }
    await probe(n++)
  }
  if (turn !== request) return
  turn = undefined
  send({ id: request, result: { stopReason: 'end_turn' } })
}

createInterface({ input: process.stdin }).on('line', (line) => {
  const { id, method, params } = JSON.parse(line)
  if (method === 'initialize') return send({ id, result: { protocolVersion: 1, agentCapabilities: { loadSession: false, mcpCapabilities: { http: true } } } })
  if (method === 'session/new') {
    session = `probe-${process.pid}`
    servers = params.mcpServers ?? []
    return send({ id, result: { sessionId: session } })
  }
  if (method === 'session/prompt') {
    turn = id
    return void work(id).catch((error) => note({ n: -1, error: String(error) }))
  }
  if (method === 'session/cancel') {
    if (turn !== undefined) send({ id: turn, result: { stopReason: 'cancelled' } })
    turn = undefined
    return
  }
  if (id !== undefined && method) send({ id, error: { code: -32601, message: 'Method not found' } })
})
