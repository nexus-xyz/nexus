// The smallest `claude` that a real engine can work with: a message with `long shift <n> of <steps>` does that many
// steps (./steps.mjs), one with `take <n> seconds` waits so long before its end, one with `ask first` asks to run a
// command and writes down what came back, one with `fail now` ends badly, and any
// other is answered with one line. `npm run perf` fills its sessions with it, so that it
// needs nothing of the repository but the engine.
import { randomUUID } from 'node:crypto'
import { appendFileSync } from 'node:fs'
import { homedir } from 'node:os'
import { join } from 'node:path'
import { createInterface } from 'node:readline'
import { work } from './steps.mjs'

if (process.argv.includes('--version')) {
  console.log('2.1.0 (Claude Code)')
  process.exit(0)
}
// The engine asks this, and for the models below, before a first session can start. Without an answer it waits long.
if (process.argv[2] === 'auth') {
  console.log(JSON.stringify({ loggedIn: true, authMethod: 'claude.ai', apiProvider: 'firstParty', subscriptionType: 'max' }))
  process.exit(0)
}
const out = (value) => process.stdout.write(`${JSON.stringify(value)}\n`)
const session_id = randomUUID()
const usage = { input_tokens: 10, output_tokens: 10 }

const end = (result, more) => out({ type: 'result', subtype: 'success', is_error: false, duration_ms: 1, num_turns: 1, result, session_id, total_cost_usd: 0, usage, ...more })
/** The turn that takes a while. */
let takes
/** What waits for the person's answer. */
let asked

createInterface({ input: process.stdin }).on('line', (line) => {
  const message = JSON.parse(line)
  if (message.request?.subtype === 'interrupt' && takes) {
    clearTimeout(takes)
    takes = undefined
    end('', { subtype: 'error_during_execution', is_error: true })
  }
  if (asked && message.type === 'control_response' && message.response?.request_id === asked) {
    asked = undefined
    appendFileSync(join(homedir(), 'answered.txt'), `${message.response.response?.behavior}\n`)
    return end('Answered.')
  }
  if (message.type === 'control_request') return out({ type: 'control_response', response: { subtype: 'success', request_id: message.request_id, response: { commands: [], models: [{ value: 'default', displayName: 'Default', description: 'The made-up model' }] } } })
  if (message.type !== 'user') return
  const { content } = message.message
  const text = typeof content === 'string' ? content : content.map((block) => block.text ?? '').join('\n')
  out({ type: 'system', subtype: 'init', session_id, cwd: process.cwd(), model: 'claude-fake-1', tools: [], mcp_servers: [], permissionMode: 'default' })
  const shift = /long shift (\d+) of (\d+)/.exec(text)
  if (shift) work(out, shift[1], Number(shift[2]))
  const done = () => {
    takes = undefined
    if (text.includes('fail now')) return end('API Error: the made-up model is not there', { is_error: true })
    out({ type: 'assistant', parent_tool_use_id: null, session_id, message: { id: `m_${randomUUID()}`, type: 'message', role: 'assistant', model: 'claude-fake-1', content: [{ type: 'text', text: 'All done.' }], usage } })
    end('All done.')
  }
  if (text.includes('ask first')) {
    asked = randomUUID()
    const [input, tool] = [{ command: 'echo bread' }, `toolu_${asked}`]
    out({ type: 'assistant', parent_tool_use_id: null, session_id, message: { id: `m_${asked}`, type: 'message', role: 'assistant', model: 'claude-fake-1', content: [{ type: 'tool_use', id: tool, name: 'Bash', input }], usage } })
    return out({ type: 'control_request', request_id: asked, request: { subtype: 'can_use_tool', tool_name: 'Bash', input, tool_use_id: tool } })
  }
  // To go on with a turn takes a moment too.
  const seconds = Number(/take (\d+) seconds/.exec(text)?.[1] ?? (text === 'Continue where you left off.' ? 2 : 0))
  if (!seconds) return done()
  // As the real one, it shows work long before the end. The engine holds a message of which nothing says that its agent took it.
  out({ type: 'assistant', parent_tool_use_id: null, session_id, message: { id: `m_${randomUUID()}`, type: 'message', role: 'assistant', model: 'claude-fake-1', content: [{ type: 'thinking', thinking: 'This takes a while.', signature: '' }], usage } })
  takes = setTimeout(done, seconds * 1000)
})
