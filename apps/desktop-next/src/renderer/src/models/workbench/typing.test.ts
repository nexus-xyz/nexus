import { expect, test } from 'vitest'
import { typing } from './typing'

function typed(answer: (data: string, at: number) => Error | undefined) {
  const writes: [string, string][] = []
  let keys = 0
  const lost = { times: 0 }
  const type = typing({
    write: async (data, key) => {
      writes.push([data, key])
      const error = answer(data, writes.length)
      if (error) throw error
    },
    most: () => 4,
    busy: (error) => (error as Error).message === 'busy',
    newKey: () => `k${++keys}`,
    dropped: () => void lost.times++,
    wait: async () => {},
  })
  return { type, writes, lost }
}

test('one write at a time, in order, and none too large', async () => {
  const { type, writes } = typed(() => undefined)
  const first = type('abcdefg')
  void type('hi')
  await first
  expect(writes.map(([data]) => data)).toEqual(['abcd', 'efgh', 'i'])
})

test('a busy server is asked again for the same write', async () => {
  const { type, writes } = typed((_, at) => (at < 3 ? new Error('busy') : undefined))
  await type('ls')
  expect(writes).toEqual([['ls', 'k1'], ['ls', 'k1'], ['ls', 'k1']])
})

test('a failed write drops what waits behind it', async () => {
  const { type, writes } = typed((data) => (data === 'abcd' ? new Error('gone') : undefined))
  await type('abcdefgh')
  await type('ok')
  expect(writes.map(([data]) => data)).toEqual(['abcd', 'ok'])
})

test('a server that stays busy drops the whole rest, and says so', async () => {
  const { type, writes, lost } = typed((data) => (data === 'rm -' ? new Error('busy') : undefined))
  await type('rm -i -rf build\r')
  expect(writes.every(([data]) => data === 'rm -')).toBe(true)
  expect(lost.times).toBe(1)
})
