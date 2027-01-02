import { expect, it } from 'vitest'
import type { SessionRow } from '@shared/nexus-kit/protocol/types'
import type { Row } from '@/models/sessions'
import { type AgentNode, crewTree, doing, linesOf, pulseOf, QUIET, repeated, tally } from './crewTree'

const row = (id: string, more: Partial<SessionRow> = {}): SessionRow => ({ id, kind: 'code', title: id, state: 'running', busy: false, openPrompts: 0, queued: 0, where: { kind: 'local' }, archived: false, createdAt: '2026-12-21T07:00:00Z', updatedAt: '2026-12-21T07:01:00Z', ...more })
const tool = (key: string, name: string, input: object, children: Row[] = []): Row => ({ kind: 'tool', key, id: key, name, input: input as Record<string, unknown>, state: 'done', children })

it('puts sub-agents and subsessions under the agent, and folds them away', () => {
  const rows = [tool('a', 'Task', { description: 'Look' }, [tool('b', 'Read', { file_path: 'x.ts' })]), tool('c', 'Bash', { command: 'ls' })]
  const all = [row('p'), row('s', { parent: 'p' }), row('t', { parent: 's' }), row('gone', { parent: 'p', archived: true })]
  const tree = crewTree(all[0]!, rows, all)
  expect(linesOf(tree, new Set()).map(({ node, depth }) => [node.id, depth])).toEqual([['p', 0], ['a', 1], ['s', 1], ['t', 2]])
  expect(tree.steps).toBe(2)
  expect(tree.children[0]!.latest).toEqual([expect.stringContaining('x.ts')])
  expect(linesOf(tree, new Set(['s'])).map(({ node }) => node.id)).toEqual(['p', 'a', 's'])
})

it('says the same of each step when the tree is made again, and reads a new row anew', () => {
  const read = tool('b', 'Read', { file_path: 'x.ts' })
  const rows = [tool('a', 'Task', { description: 'Look' }, [read]), tool('c', 'Bash', { command: 'ls' })]
  const first = crewTree(row('p'), rows, [])
  expect(crewTree(row('p'), [...rows], [])).toEqual(first)
  // A sub-agent's next step comes as a new row for its call.
  const grown = [{ ...rows[0]!, children: [read, tool('d', 'Grep', { pattern: 'needle' })] } as Row, rows[1]!]
  expect(crewTree(row('p'), grown, []).children[0]!.latest).toEqual([first.children[0]!.latest[0], expect.stringContaining('needle')])
})

type ToolRow = Extract<Row, { kind: 'tool' }>
const step = (key: string, more: Partial<ToolRow> = {}): ToolRow => ({ ...(tool(key, 'Bash', { command: 'pnpm test checkout' }) as ToolRow), ...more })
const failing = (key: string) => step(key, { state: 'failed', output: 'FAIL checkout\nTimeout of 5000ms exceeded' })
const node = (more: Partial<AgentNode>): AgentNode => ({ id: 'n', kind: 'task', name: 'n', state: 'running', latest: [], beats: [], session: 's', children: [], ...more })

it('calls an agent stuck once the same command fails the same way three times, and not after it worked', () => {
  const edit = tool('e', 'Edit', { file_path: 'a.ts' }) as ToolRow
  expect(repeated([failing('1'), edit, failing('2')])).toBeUndefined()
  expect(repeated([failing('1'), edit, failing('2'), edit, failing('3')])).toBe(3)
  expect(repeated([failing('1'), failing('2'), failing('3'), step('4')])).toBeUndefined()
  expect(repeated([failing('1'), failing('2'), step('3', { state: 'failed', output: 'another error' })])).toBeUndefined()
})

it('says what an agent does in a few words, and which of them want a look', () => {
  const at = Date.parse('2026-12-30T12:00:00Z')
  expect(doing(node({ state: 'needs' }), at)).toEqual({ words: 'Waiting for you', look: true })
  expect(doing(node({ stuck: 4 }), at)).toEqual({ words: 'Stuck: the same error 4 times', look: true })
  expect(doing(node({ beats: [at - QUIET - 60_000] }), at)).toEqual({ words: 'Silent for 6 minutes', look: true })
  expect(doing(node({ beats: [at - QUIET - 60_000], now: 'Running npm test' }), at)).toEqual({ words: 'Running npm test', look: false })
  expect(doing(node({ state: 'completed', steps: 18 }), at).words).toBe('Done · 18 steps')
  const root = node({ kind: 'lead', children: [node({ id: 'a', state: 'needs' }), node({ id: 'b', stuck: 3 }), node({ id: 'c', state: 'completed' })] })
  expect(tally(root, at)).toEqual({ look: 2, working: 1, done: 1 })
})

it('counts the steps of each minute of the last half hour, the newest at the end', () => {
  const at = Date.parse('2026-12-30T12:00:30Z')
  const bars = pulseOf([at - 10_000, at - 20_000, at - 90_000, at - 40 * 60_000], at)
  expect(bars).toHaveLength(30)
  expect(bars.slice(-2)).toEqual([0.5, 1])
  expect(bars.slice(0, -2).every((bar) => bar === 0)).toBe(true)
})
