import { expect, test, vi } from 'vitest'

vi.stubGlobal('localStorage', { getItem: () => null, setItem: () => {} })
vi.mock('@/services/platform', () => ({ call: async () => ({}), platform: () => ({}) }))
const { undone } = await import('./discard')

const hunk = (oldStart: number, newStart: number, ...lines: string[]) => ({ oldStart, newStart, oldLines: 0, newLines: 0, lines })

test('one part goes back and the other stays', () => {
  const now = 'ONE\ntwo\nthree\nfour\nFIVE\n'
  const first = hunk(1, 1, '-one', '+ONE', ' two')
  const last = hunk(4, 4, ' four', '-five', '+FIVE')
  expect(undone(now, [first])).toBe('one\ntwo\nthree\nfour\nFIVE\n')
  expect(undone(now, [first, last])).toBe('one\ntwo\nthree\nfour\nfive\n')
})

test('added and removed lines, and the newline at the end', () => {
  expect(undone('a\nb\nc\n', [hunk(1, 1, ' a', '+b', ' c')])).toBe('a\nc\n')
  expect(undone('a\n', [hunk(1, 1, ' a', '-b')])).toBe('a\nb\n')
  expect(undone('a\nB\n', [hunk(1, 1, ' a', '-b', '\\ No newline at end of file', '+B')])).toBe('a\nb')
  expect(undone('a\r\nB\r\n', [hunk(1, 1, ' a\r', '-b\r', '+B\r')])).toBe('a\r\nb\r\n')
  // A deleted file comes back.
  expect(undone('', [hunk(1, 0, '-a', '-b')])).toBe('a\nb\n')
})

test('a file that is not as shown is left alone', () => {
  expect(undone('other\n', [hunk(1, 1, '-one', '+ONE')])).toBeNull()
})
