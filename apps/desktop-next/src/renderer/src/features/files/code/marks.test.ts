import { expect, test } from 'vitest'
import { compare } from './marks'

const marks = (was: string, now: string) => compare(was, now).marks.map(({ line, mark }) => `${line} ${mark}`)

test('added lines, changed lines, and lines that are gone', () => {
  expect(marks('a\nb\nc\n', 'a\nb\nnew\nc\n')).toEqual(['3 added'])
  expect(marks('a\nb\nc\n', 'a\nB\nc\n')).toEqual(['2 modified'])
  expect(marks('a\nb\nc\n', 'a\nc\n')).toEqual(['2 deleted'])
})

test('a replaced part: as many changed lines as both sides have, then the new ones or the gap', () => {
  expect(marks('a\nold\nz\n', 'a\none\ntwo\nthree\nz\n')).toEqual(['2 modified', '3 added', '4 added'])
  expect(marks('a\nold1\nold2\nold3\nz\n', 'a\nnew\nz\n')).toEqual(['2 modified', '3 deleted'])
})

test('a new file is all new, and other line ends are no change', () => {
  expect(marks('', 'x\ny')).toEqual(['1 added', '2 added'])
  expect(marks('a\r\nb\r\n', 'a\nb\n')).toEqual([])
})

test('each line knows which line of the last commit it is', () => {
  expect(compare('a\nb\nc\nd', 'a\nnew\nc\nmore\nd').was).toEqual([0, -1, 2, -1, 3])
})
