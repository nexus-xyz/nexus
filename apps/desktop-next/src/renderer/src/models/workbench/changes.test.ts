import { expect, test, vi } from 'vitest'
import { readTree } from './changes'

const calls = vi.hoisted(() => ({ lists: { head: [] as string[][], session: [] as string[][] } }))
vi.mock('./server', () => ({ offers: () => true, serverOf: () => 'local' }))
vi.mock('../change', () => ({
  inSession: (_: string, __: string, { against }: { against: { kind: 'head' | 'session' } }) => Promise.resolve({ files: calls.lists[against.kind].shift()!.map((path) => ({ path })) }),
}))

test('a file that the agent writes between the two lists is still its own', async () => {
  calls.lists = { head: [['a.txt']], session: [[], ['a.txt']] }
  expect((await readTree('s')).own).toEqual(new Set(['a.txt']))
  // One that really is somebody else's stays that.
  calls.lists = { head: [['a.txt', 'mine.txt']], session: [['a.txt'], ['a.txt']] }
  expect((await readTree('s')).own).toEqual(new Set(['a.txt']))
  expect(calls.lists.session).toEqual([])
})
