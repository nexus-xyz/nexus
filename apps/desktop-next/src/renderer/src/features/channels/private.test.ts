import { expect, test } from 'vitest'
import type { BoardMessage } from '@shared/rest/board'
import { wire } from './private'

const message = (text: string, deleted = false) => ({ text, deleted, actor: 'nexus:user:u', author: null }) as BoardMessage

test('the last ten live messages go with the question, in order, and a long talk drops the oldest', () => {
  const all = [...Array.from({ length: 14 }, (_, at) => message(`m${at}`)), message('gone', true)]
  const sent = wire('What now?', all, () => 'Ana', () => undefined)
  expect(sent.startsWith('What now?\n\nAnswer privately.')).toBe(true)
  expect([...sent.matchAll(/"text":"(m\d+)"/g)].map((found) => found[1])).toEqual(['m4', 'm5', 'm6', 'm7', 'm8', 'm9', 'm10', 'm11', 'm12', 'm13'])
  const long = wire('q'.repeat(6000), Array.from({ length: 10 }, (_, at) => message(`${at}${'x'.repeat(940)}`)), () => 'Ana', () => undefined)
  expect([...long].length).toBeLessThanOrEqual(8000)
  expect(long).toContain('"text":"9x')
  expect(long).not.toContain('"text":"0x')
})
