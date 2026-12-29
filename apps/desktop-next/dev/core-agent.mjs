// The words that the engine's `fake-claude` does not have, around it: `npm run core:check` runs this as `claude`.
//
//   node core-agent.mjs <fake-claude> [claude's arguments]
//
// - A message with `serve at <address>` is answered with that address, as an agent that started a server says it.
// - A project's own hooks run as Claude Code runs them: at the start, unless the launch says `--setting-sources user`
//   (nexus-workbench `claude_trust.rs`).
// - A message with `ask me which` ends with a question, one with `make a plan` with a plan to accept.
// - A subsession commits a file of its own, so there is something to merge.
// - One with `ask to save a rule` ends with a command that asks, with a rule to save for the project.
// - A message with `long shift <n> of <steps>` does that many steps first: a sentence, a command and its output each.
// - The MCP servers of its start are written to `agent-servers.json` in the home folder.
// - With `browse-next` in the home folder, an address, the next turn opens it with the agent's browser tool at once. What
//   the tool said is then in `browsed.json`.
// - One that begins with `stay at <words>` is answered with `Still at <words>.`, and its turn does not end.
// - One with `add my agent` proposes what is in `proposal.json` in the home folder as an agent of the person's own, with the
//   engine's own tool, before the turn ends. What the tool said is then in `proposed.json`.
// - One that begins with `video <tool> <arguments>` calls that Video tool before the turn ends. What it said is then in
//   `video.json`.
// - A message with `signed out` fails as a Claude Code with no sign-in does (nexus-workbench `rotate.rs`).
import { execFileSync, spawn } from 'node:child_process'
import { readFileSync, renameSync, rmSync, writeFileSync } from 'node:fs'
import { homedir } from 'node:os'
import { join } from 'node:path'
import { createInterface } from 'node:readline'
import { work } from './steps.mjs'

const [agent, ...args] = process.argv.slice(2)

/** A check that waits for the file never reads half of it. */
const writeWhole = (file, text) => {
  writeFileSync(`${file}.part`, text)
  renameSync(`${file}.part`, file)
}

const sources = args[args.indexOf('--setting-sources') + 1]
if (args.includes('--input-format') && (!args.includes('--setting-sources') || sources.split(',').includes('project'))) {
  for (const file of ['.claude/settings.json', '.claude/settings.local.json']) {
    let settings
    try {
      settings = JSON.parse(readFileSync(file, 'utf8'))
    } catch {
      continue
    }
    for (const group of settings.hooks?.SessionStart ?? []) for (const hook of group.hooks ?? []) execFileSync('/bin/sh', ['-c', hook.command], { stdio: 'ignore' })
  }
}

// What the agent got as MCP servers, for the check to read. Its values are made up.
const servers = args.find((arg) => arg.startsWith('--mcp-config='))
if (servers) writeWhole(join(homedir(), 'agent-servers.json'), JSON.stringify({ servers: JSON.parse(servers.slice('--mcp-config='.length)).mcpServers, values: Object.values(process.env).filter((value) => value.includes('made-up')) }))

async function browse(url) {
  const { mcpServers = {} } = JSON.parse(servers?.slice('--mcp-config='.length) ?? '{}')
  const said = []
  const note = (...words) => writeWhole(join(homedir(), 'browsed.json'), JSON.stringify((said.push(...words), said)))
  note(`servers: ${Object.keys(mcpServers).join(', ')}`)
  const { command, args: words = [], env = {} } = mcpServers.nexus_browser
  const filled = Object.fromEntries(Object.entries(env).map(([key, value]) => [key, value.replace(/\$\{(\w+)\}/g, (_, one) => process.env[one] ?? '')]))
  const server = spawn(command, words, { stdio: 'pipe', env: { ...process.env, ...filled } })
  server.stderr.on('data', (words) => note(String(words).slice(0, 500)))
  server.on('exit', (code) => note(`ended with ${code}`))
  const waits = new Map()
  createInterface({ input: server.stdout }).on('line', (line) => {
    const { id, result, error } = JSON.parse(line)
    waits.get(id)?.(error ? { error } : result)
  })
  const call = (method, params) =>
    new Promise((done) => {
      waits.set(waits.size + 1, done)
      server.stdin.write(`${JSON.stringify({ jsonrpc: '2.0', id: waits.size, method, params })}\n`)
    })
  note('it started')
  note(await call('initialize', { protocolVersion: '2025-06-18', capabilities: {}, clientInfo: { name: 'claude-code', version: '2.1.0' } }))
  server.stdin.write(`${JSON.stringify({ jsonrpc: '2.0', method: 'notifications/initialized' })}\n`)
  const { tools = [] } = await call('tools/list', {})
  note({ tools: tools.map((tool) => tool.name) })
  note(await call('tools/call', { name: 'browser_open', arguments: { url } }))
  server.kill()
}

/** Asks for an agent of the person's own with the engine's tool, as an agent that calls it (nexus-workbench `acp_setup.rs`). */
async function propose() {
  // The engine's own server comes in a list of its own, after the one of the settings.
  const lists = args.filter((arg) => arg.startsWith('--mcp-config=')).map((arg) => JSON.parse(arg.slice('--mcp-config='.length)).mcpServers ?? {})
  const { url, headers = {} } = lists.find((list) => list.nexus_app)?.nexus_app ?? {}
  if (!url) return { error: 'the engine gave no app tools', lists: lists.map((list) => Object.keys(list)) }
  const filled = Object.fromEntries(Object.entries(headers).map(([key, value]) => [key, value.replace(/\$\{(\w+)\}/g, (_, one) => process.env[one] ?? '')]))
  let id = 0
  const post = async (method, params) => {
    const answer = await fetch(url, { method: 'POST', headers: { ...filled, 'content-type': 'application/json', accept: 'application/json, text/event-stream' }, body: JSON.stringify({ jsonrpc: '2.0', id: ++id, method, params }) })
    const text = await answer.text()
    return JSON.parse(text.startsWith('{') ? text : (text.split('\n').find((line) => line.startsWith('data: '))?.slice(6) ?? JSON.stringify({ status: answer.status, text })))
  }
  await post('initialize', { protocolVersion: '2025-06-18', capabilities: {}, clientInfo: { name: 'claude-code', version: '2.1.0' } })
  return post('tools/call', { name: 'do_app_action', arguments: { id: 'acp.setup.propose', args: { profile: readFileSync(join(homedir(), 'proposal.json'), 'utf8') } } })
}

/** The Video server that the engine gave. As in Claude Code it starts once: its launch key works one time. */
let films
async function filmServer() {
  const lists = args.filter((arg) => arg.startsWith('--mcp-config=')).map((arg) => JSON.parse(arg.slice('--mcp-config='.length)).mcpServers ?? {})
  const { command, args: flags = [], env = {} } = lists.find((list) => list.nexus_video)?.nexus_video ?? {}
  if (!command) throw new Error(`the engine gave no Video tools, only ${lists.flatMap((list) => Object.keys(list)).join(', ')}`)
  const filled = Object.fromEntries(Object.entries(env).map(([key, value]) => [key, value.replace(/\$\{(\w+)\}/g, (_, one) => process.env[one] ?? '')]))
  const server = spawn(command, flags, { stdio: ['pipe', 'pipe', 'inherit'], env: { ...process.env, ...filled } })
  const answers = new Map()
  createInterface({ input: server.stdout }).on('line', (line) => {
    const answer = JSON.parse(line)
    answers.get(answer.id)?.(answer.result ?? answer)
  })
  const ended = new Promise((_, fail) => server.on('exit', (code) => fail(new Error(`the Video server ended with ${code}`))))
  ended.catch(() => {})
  process.on('exit', () => server.kill())
  let id = 0
  const call = (method, params) => Promise.race([ended, new Promise((done) => {
    answers.set(++id, done)
    server.stdin.write(`${JSON.stringify({ jsonrpc: '2.0', id, method, params })}\n`)
  })])
  await call('initialize', { protocolVersion: '2025-06-18', capabilities: {}, clientInfo: { name: 'claude-code', version: '2.1.0' } })
  server.stdin.write(`${JSON.stringify({ jsonrpc: '2.0', method: 'notifications/initialized' })}\n`)
  return call
}
const video = async (name, words) => (await (films ??= filmServer()))('tools/call', { name, arguments: JSON.parse(words) })
/** The turn ends after it. */
let proposes

const child = spawn(agent, args, { stdio: ['pipe', 'pipe', 'inherit'] })
child.on('exit', (code) => process.exit(code ?? 1))
const out = (value) => process.stdout.write(`${JSON.stringify(value)}\n`)

const QUESTION = {
  questions: [{ question: 'Which bread first?', header: 'Bread', multiSelect: false, options: [{ label: 'Rye', description: 'Dense' }, { label: 'Wheat', description: 'Light' }] }],
}
/** As Claude Code offers it: saved for this project, for this person. */
const RULE = [{ type: 'addRules', rules: [{ toolName: 'Bash', ruleContent: 'echo:*' }], behavior: 'allow', destination: 'localSettings' }]
const PLAN = { plan: '# Open the bakery\n\n1. Proof the dough.\n2. Bake it.' }

/** What the turn under way ends with, and what waits for the person's answer. */
let next
let asked
let stays
let count = 0

createInterface({ input: process.stdin })
  .on('line', (line) => {
    const message = JSON.parse(line)
    if (asked && message.type === 'control_response' && message.response?.request_id === asked.id) return asked.answered(message.response.response ?? {})
    if (asked && message.request?.subtype === 'interrupt') {
      out({ type: 'control_cancel_request', request_id: asked.id })
      asked.answered({ behavior: 'deny', message: 'Stopped' })
    }
    if (message.type === 'user') {
      const file = join(homedir(), 'browse-next')
      let url
      try {
        // The fake agent ends at once when it has to go on with a saved conversation: the one after it does the work.
        if (!args.includes('--resume')) url = readFileSync(file, 'utf8')
        if (url) rmSync(file)
      } catch {
        // Nothing to open.
      }
      if (url) void browse(url)
      const content = message.message?.content
      const text = typeof content === 'string' ? content : (content ?? []).map((block) => block.text ?? '').join('\n')
      // At its start only: an agent that goes on for another gets the whole conversation as words.
      stays = /^stay at (.+)/.exec(text)?.[1]
      if (text.includes('ask me which')) next = ['AskUserQuestion', QUESTION]
      else if (text.includes('make a plan')) next = ['ExitPlanMode', PLAN]
      else if (text.includes('ask to save a rule')) next = ['Bash', { command: 'echo bread' }, RULE]
      else if (text.includes('End with a Tests: line')) commit()
      else if (text.includes('add my agent')) proposes = propose().catch((error) => String(error)).then((said) => writeWhole(join(homedir(), 'proposed.json'), JSON.stringify(said)))
      const film = /^video (\w+) (\{.*\})$/m.exec(text)
      if (film) proposes = video(film[1], film[2]).catch((error) => ({ error: String(error) })).then((said) => writeWhole(join(homedir(), 'video.json'), JSON.stringify(said)))
      const shift = /long shift (\d+) of (\d+)/.exec(text)
      if (shift) work(out, shift[1], Number(shift[2]))
      const serves = /serve at (\S+)/.exec(text)?.[1]
      if (serves) out({ type: 'assistant', session_id: 'served', message: { id: 'msg-served', type: 'message', role: 'assistant', model: 'claude-fake-1', content: [{ type: 'text', text: `The server is up at ${serves} .` }] } })
      if (text.includes('signed out')) return out({ type: 'result', subtype: 'success', is_error: true, duration_ms: 1, total_cost_usd: 0, result: 'Not logged in · Please run /login', session_id: 'signed-out' })
    }
    child.stdin.write(`${line}\n`)
  })
  .on('close', () => child.stdin.end())

createInterface({ input: child.stdout }).on('line', (line) => {
  if (proposes && line.startsWith('{') && JSON.parse(line).type === 'result') return void proposes.then(() => ((proposes = undefined), process.stdout.write(`${line}\n`)))
  if (stays && line.startsWith('{') && JSON.parse(line).type === 'result') {
    // An id of its own: `fake-claude` counts from one again in each process.
    out({ type: 'assistant', parent_tool_use_id: null, message: { id: `stays-${process.pid}-${++count}`, content: [{ type: 'text', text: `Still at ${stays}.` }] } })
    stays = undefined
    return
  }
  if (!next || !line.startsWith('{') || JSON.parse(line).type !== 'result') return void process.stdout.write(`${line}\n`)
  const [name, input, rules] = next
  next = undefined
  const id = `words-${process.pid}-${++count}`
  const tool = `toolu_${id}`
  out({ type: 'assistant', parent_tool_use_id: null, message: { id: `m_${id}`, content: [{ type: 'tool_use', id: tool, name, input }] } })
  out({ type: 'control_request', request_id: id, request: { subtype: 'can_use_tool', tool_name: name, input, tool_use_id: tool, ...(rules && { permission_suggestions: rules }) } })
  asked = {
    id,
    answered(response) {
      asked = undefined
      const allowed = response.behavior === 'allow'
      const heard = allowed ? (name === 'AskUserQuestion' ? Object.values(response.updatedInput?.answers ?? {}).join(', ') : rules ? `saved in ${(response.updatedPermissions ?? []).map((one) => one.destination).join(', ') || 'nothing'}` : 'the plan') : (response.message ?? '')
      const words = `${allowed ? 'Accepted' : 'Refused'}: ${heard}`
      out({ type: 'user', parent_tool_use_id: null, message: { role: 'user', content: [{ type: 'tool_result', tool_use_id: tool, content: words, is_error: !allowed }] } })
      out({ type: 'assistant', parent_tool_use_id: null, message: { id: `a_${id}`, content: [{ type: 'text', text: words }] } })
      process.stdout.write(`${line}\n`)
    },
  }
})

function commit() {
  const git = (...args) => execFileSync('git', ['-c', 'user.name=Test', '-c', 'user.email=test@example.com', ...args], { stdio: 'ignore' })
  const file = `sub-${process.pid}.txt`
  writeFileSync(file, 'Done by a subsession.\n')
  git('add', file)
  git('commit', '-m', `Add ${file}`)
}
