import { commandOf } from '@/features/session'
import type { Row } from '@/models/sessions'

// What the agent does, read from the session's rows, as one short sentence a voice can say: the step under way
// ("Running the tests."), and the milestones it reaches ("Changed parser.rs."). Plain rules, no model. A port of
// crates/nexus-desktop-voice/src/progress.rs.

export const THINKING = 'The agent is thinking it through.'
const TESTS = ['cargo test', 'cargo nextest', 'npm test', 'npm run test', 'pnpm test', 'pnpm run test', 'yarn test', 'bun test', 'pytest', 'go test', 'jest', 'vitest', 'make test', 'rspec', 'mvn test', 'gradle test', 'swift test']
const READS = new Set(['read', 'grep', 'glob', 'ls', 'search', 'find', 'read_file', 'list_dir'])
const EDITS = new Set(['Edit', 'MultiEdit', 'Write', 'NotebookEdit', 'apply_patch'])

export interface Reading {
  /** The step under way. Undefined at rest. */
  now?: string
  /** The newest milestone since the last read. */
  milestone?: string
}

type Tool = Extract<Row, { kind: 'tool' }>
const inner = (rows: readonly Row[]): Tool[] => rows.flatMap((row) => (row.kind === 'tool' ? [row, ...inner(row.children)] : []))
const text = (value: unknown) => (typeof value === 'string' ? value : undefined)
const fileOf = ({ name, input }: Tool) => (EDITS.has(name) ? (text(input.file_path) ?? text(input.notebook_path) ?? text(input.path)) : undefined)?.split(/[/\\]/).at(-1)
const shellOf = ({ name, input }: Tool) => commandOf(null, name, input) ?? text(input.command) ?? (Array.isArray(input.command) ? input.command.join(' ') : undefined)
const runsTests = (command: string) => TESTS.some((test) => command.toLowerCase().includes(test))
const testsFailed = (output: string) => /FAILED|FAIL /.test(output) || /(?:^|[\s,;])0*[1-9]\d*[\s,;](?:failed|failing)/.test(output)
const running = (one: Tool) => one.state === 'running' || one.state === 'waiting'
const step = (words: string) => words.trim().replace(/[.!?]+$/, '')

interface Todo {
  content: string
  status: string
}
/** The agent's plan, as its last list says it. */
function planOf(tools: readonly Tool[]): Todo[] {
  const list = tools.findLast(({ name }) => name === 'TodoWrite')?.input.todos
  return Array.isArray(list) ? (list as Partial<Todo>[]).flatMap((one) => (typeof one?.content === 'string' ? [{ content: one.content, status: String(one.status) }] : [])) : []
}

export class Progress {
  #readOnce = false
  #tools = new Set<string>()
  #steps = new Set<string>()

  read(rows: readonly Row[]): Reading {
    const asked = rows.findLastIndex((row) => row.kind === 'user')
    if (asked < 0) return {}
    const turn = rows.slice(asked + 1)
    const tools = inner(turn)
    let milestone: string | undefined
    for (const one of tools) milestone = this.#reached(one) ?? milestone
    for (const { content, status } of planOf(tools)) {
      if (status !== 'completed' || this.#steps.has(content)) continue
      this.#steps.add(content)
      milestone = `Finished: ${step(content)}.`
    }
    // The first read only notes what is there.
    if (!this.#readOnce) milestone = undefined
    this.#readOnce = true
    return { now: turn.some((row) => row.kind === 'end') ? undefined : doing(tools), milestone }
  }

  #reached(one: Tool): string | undefined {
    if (running(one) || this.#tools.has(one.id)) return undefined
    this.#tools.add(one.id)
    if (one.state !== 'done' && one.state !== 'failed') return undefined
    const failed = one.state === 'failed'
    const file = fileOf(one)
    if (file) return failed ? undefined : `Changed ${file}.`
    const command = shellOf(one)
    if (!command) return undefined
    if (runsTests(command)) return failed || testsFailed(one.output ?? '') ? 'The tests failed.' : 'The tests passed.'
    return failed ? 'A command failed.' : undefined
  }
}

function doing(tools: readonly Tool[]): string {
  const last = tools.at(-1)
  if (last && running(last)) {
    const file = fileOf(last)
    if (file) return `Editing ${file}.`
    const command = shellOf(last)
    if (command) return runsTests(command) ? 'Running the tests.' : 'Running a command.'
    return READS.has(last.name.toLowerCase()) ? 'Reading the code.' : 'Using a tool.'
  }
  const now = planOf(tools).find(({ status }) => status === 'in_progress')
  return now ? `Working on: ${step(now.content)}.` : THINKING
}
