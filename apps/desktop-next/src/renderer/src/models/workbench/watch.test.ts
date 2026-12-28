import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import { queryClient } from '@/services/query'
import { watchChanges } from './watch'

const opened = vi.hoisted(() => [] as ((item: unknown) => void)[])
vi.mock('./server', () => ({ serverOf: () => 'local' }))
vi.mock('@/services/core', () => ({
  core: () => ({
    watchSessionChanges: (_: unknown, take: (item: unknown) => void) => {
      opened.push(take)
      take({ kind: 'started' })
      return { end() {} }
    },
  }),
}))

const keys = {
  git: ['git', ''],
  list: ['files', 'list', false],
  a: ['files', 'file', 'a.txt'],
  b: ['files', 'file', 'b.txt'],
  turn: ['diffs', '', 'turn:t1'],
  head: ['diffs', '', 'head'],
  terminals: ['terminals'],
}
const stale = () => Object.entries(keys).flatMap(([name, key]) => (queryClient.getQueryState(['workbench', 's', ...key])?.isInvalidated ? [name] : []))
const fill = () => Object.values(keys).forEach((key) => queryClient.setQueryData(['workbench', 's', ...key], 1))
const changed = (...files: string[]) => opened[0]!({ kind: 'push', push: { files: files.map((path) => ({ path, status: 'modified' })) } })

beforeEach(() => vi.useFakeTimers())
afterEach(() => vi.useRealTimers())

test('one watch for all views, which reads again only what a change touches, and not after waiting for ever', async () => {
  const stop = watchChanges('s')
  const other = watchChanges('s')
  expect(opened).toHaveLength(1)
  queryClient.setQueryData(['workbench', 's', 'git', '', 'tree'], { files: [{ path: 'a.txt', status: 'modified' }] })
  changed('a.txt')
  fill()

  // The same file again: its text, not the names of all files.
  changed('a.txt')
  await vi.advanceTimersByTimeAsync(700)
  expect(stale()).toEqual(['git', 'a', 'head'])

  // An agent that does not pause is still read within two seconds.
  fill()
  for (let i = 0; i < 6; i++) {
    changed('a.txt', 'b.txt')
    await vi.advanceTimersByTimeAsync(400)
  }
  expect(stale()).toEqual(['git', 'list', 'a', 'b', 'head'])
  stop()
  other()
})

test('a file written between what a view read and the first list of the watch is read', async () => {
  opened.length = 0
  queryClient.setQueryData(['workbench', 's', 'git', '', 'tree'], { files: [] })
  const stop = watchChanges('s')
  fill()
  changed()
  await vi.advanceTimersByTimeAsync(700)
  expect(stale()).toEqual([])
  stop()

  opened.length = 0
  const again = watchChanges('s')
  changed('a.txt')
  await vi.advanceTimersByTimeAsync(700)
  expect(stale()).toEqual(['git', 'list', 'a', 'b', 'head'])
  again()
})
