import { expect, test } from 'vitest'
import { peekLines } from './peekLines'

const file = (lines: number) => Array.from({ length: lines }, (_, at) => `line ${at + 1}`).join('\n') + '\n'

test('a short file is there whole, with the named line in the middle', () => {
  expect(peekLines(file(20), 9)).toEqual({ text: file(20).trimEnd(), first: 1, line: 9, top: 4 })
})
test('a line that the file does not have opens it at its end', () => {
  expect(peekLines(file(5), 40)).toMatchObject({ first: 1, line: undefined, top: 1 })
  expect(peekLines(file(20), 40)).toMatchObject({ first: 1, line: undefined, top: 9 })
  const long = peekLines(file(5_000), 9_000)
  expect(long).toMatchObject({ first: 4_401, line: undefined, top: 4_989 })
  expect(long.text.endsWith('line 5000')).toBe(true)
})
test('without a line it opens at its start', () => {
  expect(peekLines(file(5_000))).toMatchObject({ first: 1, line: undefined, top: 1 })
})
test('a long file is cut around the named line, also near its end', () => {
  const middle = peekLines(file(5_000), 2_000)
  expect(middle.first).toBe(1_700)
  expect(middle.text.split('\n')).toHaveLength(600)
  const end = peekLines(file(5_000), 4_999)
  expect(end.text.endsWith('line 5000')).toBe(true)
  expect(end.text.split('\n')).toHaveLength(600)
})
