import { expect, test } from 'vitest'
import { merged } from './cloudStarts'

const one = (turn: string, text = turn) => ({ turn, text })

test('what waits keeps the order and the words of the server, and nothing that it no longer tells is lost', () => {
  expect(merged([one('a'), one('b')], [one('b', 'changed'), one('a')])).toEqual([one('b', 'changed'), one('a')])
  expect(merged([one('a'), one('b')], [one('b')])).toEqual([one('b'), one('a')])
})
