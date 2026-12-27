import { describe, expect, it } from 'vitest'
import type { Row } from '@/models/sessions'
import { madeBy } from './made'

const tool = (key: string, name: string, input: object, more: object = {}) => ({ kind: 'tool', key, id: key, name, input, state: 'done', children: [], ...more }) as unknown as Row
const end = (key: string) => ({ kind: 'end', key, seq: 1, status: 'completed' }) as Row
const edit = (key: string, path: string, more: object = {}) => tool(key, 'Edit', { file_path: path, old_string: 'a', new_string: 'b\nc' }, more)

describe('what a turn made', () => {
  it('adds up each file, also the work of its agents, and leaves out what was only read or failed', () => {
    const rows = [edit('0', '/w/before.ts'), end('e0'), edit('1', '/w/a.ts'), edit('2', '/w/a.ts'), tool('3', 'Read', { file_path: '/w/r.ts' }), edit('4', '/w/no.ts', { state: 'failed' }), tool('5', 'Task', {}, { children: [edit('6', '/w/b.ts')] }), end('e1')]
    expect(madeBy(rows, 'e1')).toEqual({ files: [{ path: '/w/a.ts', added: 4, removed: 2 }, { path: '/w/b.ts', added: 2, removed: 1 }], pages: [] })
  })
  it('names a page that a command published, and not one whose own card shows', () => {
    const rows = [tool('1', 'Bash', {}, { output: 'View it: https://nexus.xyz/app/acme/pages/pag_1' }), tool('2', 'mcp__nexus__createPage', {}, { output: JSON.stringify({ page: { id: 'pag_2' } }) }), end('e')]
    expect(madeBy(rows, 'e')?.pages).toEqual([{ id: 'pag_1', title: undefined }])
  })
  it('is the same object until older rows of the turn come in', () => {
    const rows = [edit('2', '/w/a.ts'), end('e')]
    const made = madeBy(rows, 'e')
    expect(madeBy([...rows], 'e')).toBe(made)
    expect(madeBy([edit('1', '/w/b.ts'), ...rows], 'e')?.files).toHaveLength(2)
  })
  it('says nothing of a turn that began in a part of the session that is not here yet', () => {
    const rows = [edit('2', '/w/a.ts'), end('e0'), edit('3', '/w/b.ts'), end('e1')]
    expect(madeBy(rows, 'e0', false)).toBeUndefined()
    expect(madeBy(rows, 'e1', false)?.files).toHaveLength(1)
    expect(madeBy([{ kind: 'user', key: 'u', text: 'Go', images: [] } as Row, ...rows], 'e0', false)?.files).toHaveLength(1)
  })
})
