import { expect, it } from 'vitest'
import type { SessionRow } from '@shared/nexus-kit/protocol/types'
import type { Row } from '@/models/sessions'
import { crewTree, linesOf } from './crewTree'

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
