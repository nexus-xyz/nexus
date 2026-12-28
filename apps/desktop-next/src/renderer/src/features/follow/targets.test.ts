import { expect, test } from 'vitest'
import type { Row } from '@/models/sessions'
import { newest, targetIn } from './targets'

const tool = (name: string, input: Record<string, unknown>, state = 'done'): Row => ({ kind: 'tool', key: name, id: name, name, input, state: state as 'done', children: [] })
const of = (...rows: Row[]) => (newest(rows) ? targetIn(newest(rows)) : undefined)

test('edits, patches, sub-agents and file links are where the pane goes', () => {
  expect(of(tool('Edit', { file_path: 'a.ts' }))).toEqual({ tool: 'changes', path: 'a.ts' })
  expect(of(tool('apply_patch', { input: '*** Begin Patch\n*** Update File: b.ts\n*** End Patch' }))).toEqual({ tool: 'changes', path: 'b.ts' })
  expect(of(tool('exec', { code: 'await tools.apply_patch("*** Add File: c.ts\\n+x")' }))).toEqual({ tool: 'changes', path: 'c.ts' })
  expect(of(tool('Task', {}, 'running'))).toEqual({ tool: 'agents' })
  expect(of({ ...tool('mcp__nexus__createPage', {}), output: '{"page":{"id":"pag_1"}}' } as Row)).toEqual({ tool: 'artifacts', page: 'pag_1' })
  expect(of({ kind: 'text', key: 't', text: 'I wrote [the notes](docs/notes.md#L3).' })).toEqual({ tool: 'files', path: 'docs/notes.md', line: 3 })
})

test('a call that has not happened, or a half written answer, moves nothing', () => {
  expect(of(tool('Edit', { file_path: 'a.ts' }, 'waiting'))).toBeUndefined()
  expect(of(tool('Edit', { file_path: 'a.ts' }, 'failed'))).toBeUndefined()
  expect(of({ kind: 'text', key: 't', text: '[x](x.ts)', streaming: true })).toBeUndefined()
})
