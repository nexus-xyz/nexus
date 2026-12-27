import { expect, it } from 'vitest'
import type { Rest } from './api'
import issues from './issues'

const read = (answer: unknown) => issues['issues.mine']!(undefined, { post: async () => answer } as unknown as Rest)

it('reads the issues, and leaves out a link that is no page', async () => {
  const one = { identifier: 'ACME-12', title: 'Fix the login loop', url: 'https://linear.example/x/issue/ACME-12', state: { name: 'Todo', type: 'unstarted' }, assignee: null }
  expect(await read({ issues: [one, { ...one, identifier: 'ACME-13', url: 'javascript:alert(1)' }, { title: 'no name' }], next: null })).toEqual([
    { id: 'ACME-12', title: 'Fix the login loop', url: one.url, state: 'Todo' },
    { id: 'ACME-13', title: 'Fix the login loop', url: '', state: 'Todo' },
  ])
  expect(await read({ issues: [] })).toEqual([])
})
it('never takes another answer for an empty list', async () => {
  await expect(read({ error: 'linear is not connected' })).rejects.toThrow()
  await expect(read([])).rejects.toThrow()
})
