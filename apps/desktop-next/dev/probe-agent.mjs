// A made-up `claude` that uses the MCP servers the engine gives its run, as Claude Code does, for `npm run
// org-switch:check` (./core-org-switch.ts). Its first message starts one long turn. In that turn it starts each stdio
// server once (the launcher starts each only once a run), proposes an agent of the person's own when the check left one
// (`$HOME/acp-profile.json`), starts a long command in the session's terminal through `nexus_app`, and then calls the
// tools again each time the check asks (`$HOME/probe-<n>`), until `$HOME/probe-end`. A probe file that names a tool
// calls that tool instead. Each answer is a line of `$HOME/probes.jsonl`, and a message of the session's. A first
// message that says "say hello" is a short turn instead.
import { spawn } from 'node:child_process'
import { randomUUID } from 'node:crypto'
import { appendFileSync, existsSync, readFileSync } from 'node:fs'
import { homedir } from 'node:os'
import { join } from 'node:path'
import { createInterface } from 'node:readline'

if (process.argv.includes('--version')) {
  console.log('2.1.0 (Claude Code)')
  process.exit(0)
}
if (process.argv[2] === 'auth') {
  console.log(JSON.stringify({ loggedIn: true, authMethod: 'claude.ai', apiProvider: 'firstParty', subscriptionType: 'max' }))
  process.exit(0)
}
const out = (value) => process.stdout.write(`${JSON.stringify(value)}\n`)
const session_id = randomUUID()
const usage = { input_tokens: 10, output_tokens: 10 }
const end = (result) => out({ type: 'result', subtype: 'success', is_error: false, duration_ms: 1, num_turns: 1, result, session_id, total_cost_usd: 0, usage })
const wait = (ms) => new Promise((done) => setTimeout(done, ms))
const note = (line) => appendFileSync(join(homedir(), 'probes.jsonl'), `${JSON.stringify(line)}\n`)
const say = (text) => out({ type: 'assistant', parent_tool_use_id: null, session_id, message: { id: `m_${randomUUID()}`, type: 'message', role: 'assistant', model: 'claude-fake-1', content: [{ type: 'text', text }], usage } })

/** Every server of every `--mcp-config=`. */
const servers = Object.assign({}, ...process.argv.filter((arg) => arg.startsWith('--mcp-config=')).map((arg) => JSON.parse(arg.slice('--mcp-config='.length)).mcpServers ?? {}))
const expand = (text) => String(text).replace(/\$\{(\w+)\}/g, (_, name) => process.env[name] ?? '')

/** `nexus_app`: one JSON-RPC request over HTTP. Its HTTP status, and its result or error. */
async function http(server, method, params) {
  const headers = { 'content-type': 'application/json', accept: 'application/json, text/event-stream' }
  for (const [name, value] of Object.entries(server.headers ?? {})) headers[name] = expand(value)
  const answer = await fetch(server.url, { method: 'POST', headers, body: JSON.stringify({ jsonrpc: '2.0', id: randomUUID(), method, params }) }).catch((error) => ({ status: 0, text: async () => String(error) }))
  const text = await answer.text()
  const json = text.split('\n').map((line) => line.replace(/^data: /, '')).flatMap((line) => {
    try {
      return [JSON.parse(line)]
    } catch {
      return []
    }
  })[0]
  return { status: answer.status, result: json?.result, error: json?.error ?? (answer.status === 200 ? undefined : text.slice(0, 300)) }
}

/** A stdio server, started once: its requests, answered in order. */
function stdio(name, server) {
  const env = { ...process.env }
  for (const [key, value] of Object.entries(server.env ?? {})) env[key] = expand(value)
  const child = spawn(server.command, server.args ?? [], { env, stdio: ['pipe', 'pipe', 'ignore'] })
  const waiting = new Map()
  createInterface({ input: child.stdout }).on('line', (line) => {
    try {
      const message = JSON.parse(line)
      waiting.get(message.id)?.(message)
      waiting.delete(message.id)
    } catch {}
  })
  child.on('exit', (code) => {
    for (const done of waiting.values()) done({ error: { message: `${name} exited (${code})` } })
    waiting.clear()
  })
  let next = 0
  const request = (method, params, ms = 15_000) =>
    new Promise((done) => {
      const id = ++next
      waiting.set(id, done)
      child.stdin.write(`${JSON.stringify({ jsonrpc: '2.0', id, method, params })}\n`)
      setTimeout(() => waiting.delete(id) && done({ error: { message: 'no answer in time' } }), ms)
    })
  return {
    child,
    request,
    ready: request('initialize', { protocolVersion: '2025-06-18', capabilities: {}, clientInfo: { name: 'probe', version: '0' } }).then(() => child.stdin.write(`${JSON.stringify({ jsonrpc: '2.0', method: 'notifications/initialized' })}\n`)),
  }
}

/** What a tool call answered, as the check reads it. A refused credential says so in words. */
const said = (answer) => JSON.stringify(answer?.error ?? answer?.result ?? answer).slice(0, 600)

/** With `$HOME/acp-profile.json`, the agent proposes it as an agent of the person's own, as one asked to set one up. */
async function propose(app) {
  const file = join(homedir(), 'acp-profile.json')
  if (!app || !existsSync(file)) return undefined
  return said(await http(app, 'tools/call', { name: 'do_app_action', arguments: { id: 'acp.setup.propose', args: { profile: readFileSync(file, 'utf8') } } }))
}

async function shift() {
  const app = servers.nexus_app
  const browser = servers.nexus_browser?.command ? stdio('nexus_browser', servers.nexus_browser) : undefined
  await browser?.ready
  const proposed = await propose(app)
  note({ n: 0, servers: Object.keys(servers), proposed, terminal: app ? said(await http(app, 'tools/call', { name: 'terminal_run', arguments: { command: 'sleep 600', request_id: 'oven', wait_ms: 0, keep_running: true } })) : 'no nexus_app' })
  for (let n = 1; !existsSync(join(homedir(), 'probe-end')); ) {
    if (!existsSync(join(homedir(), `probe-${n}`))) {
      await wait(100)
      continue
    }
    // A probe that names a `nexus_app` tool (`{"tool": …, "arguments": …}`) calls that one, and notes its answer whole.
    const asked = readFileSync(join(homedir(), `probe-${n}`), 'utf8').trim()
    if (asked) {
      const { tool, arguments: args } = JSON.parse(asked)
      const answer = app ? await http(app, 'tools/call', { name: tool, arguments: args ?? {} }) : undefined
      const text = answer?.result?.content?.[0]?.text
      let value = text
      try {
        value = JSON.parse(text)
      } catch {}
      note({ n, app: answer?.status ?? 0, tool, refused: Boolean(answer?.error || answer?.result?.isError), answer: answer?.error ?? value })
      n++
      continue
    }
    const list = app ? await http(app, 'tools/call', { name: 'terminal_list', arguments: {} }) : undefined
    const tabs = browser ? await browser.request('tools/call', { name: 'browser_tabs', arguments: {} }) : undefined
    note({ n, app: list?.status ?? 0, terminals: said(list), browser: tabs ? said(tabs) : 'no nexus_browser' })
    // The work goes on: an event of the session's, which session sync uploads.
    say(`Probe ${n} done.`)
    n++
  }
  browser?.child.kill()
}

createInterface({ input: process.stdin }).on('line', (line) => {
  const message = JSON.parse(line)
  if (message.type === 'control_request') return out({ type: 'control_response', response: { subtype: 'success', request_id: message.request_id, response: { commands: [], models: [{ value: 'default', displayName: 'Default', description: 'The made-up model' }] } } })
  if (message.type !== 'user') return
  out({ type: 'system', subtype: 'init', session_id, cwd: process.cwd(), model: 'claude-fake-1', tools: [], mcp_servers: [], permissionMode: 'default' })
  // "Say hello": a short turn, with no tools.
  if (JSON.stringify(message.message ?? '').includes('say hello')) return (say('Hello.'), end('Hello.'))
  out({ type: 'assistant', parent_tool_use_id: null, session_id, message: { id: `m_${randomUUID()}`, type: 'message', role: 'assistant', model: 'claude-fake-1', content: [{ type: 'thinking', thinking: 'Working with the tools.', signature: '' }], usage } })
  void shift().then(
    () => end('All done.'),
    (error) => (note({ n: -1, error: String(error) }), end('All done.')),
  )
})
