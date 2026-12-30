import { expect, test } from 'vitest'
import type { Row } from '@/models/sessions'
import { endsWithQuestion, firstWords, outcomeOf } from './outcome'

test('a card says the first sentence that says something', () => {
  expect(firstWords('Three screens instead of seven. They work on phones too.')).toBe('Three screens instead of seven.')
  expect(firstWords('Done. The test now waits for the order. CI is green.')).toBe('Done. The test now waits for the order.')
  expect(firstWords('## Summary\n\n**Fixed** in `login.ts`, see [the page](https://a.example).')).toBe('Fixed in login.ts, see the page.')
  expect(firstWords('```ts\nconst a = 1\n```\nIt is one now.')).toBe('It is one now.')
  expect(firstWords('Done.\n\nThe runner has Node 22.')).toBe('Done. The runner has Node 22.')
  expect(firstWords('What I changed in this turn:\n- One')).toBe('What I changed in this turn.')
  expect(firstWords('')).toBe('')
  expect(firstWords('word '.repeat(60)).length).toBeLessThan(142)
})

test('it asks when its last line is a question', () => {
  expect(endsWithQuestion('All pass. Do you want me to open a pull request?')).toBe(true)
  expect(endsWithQuestion('Shall I go on? **(yes?)**')).toBe(true)
  expect(endsWithQuestion('Why? Because it was slow.')).toBe(false)
})

const tool = (name: string, input: Record<string, unknown>, more: object = {}): Row => ({ kind: 'tool', key: name + JSON.stringify(input), id: name, name, input, state: 'done', children: [], ...more })
test('it has what the last turn made, and nothing of the turns before', () => {
  const rows: Row[] = [
    { kind: 'user', key: 'u1', text: 'One', images: [] },
    tool('Edit', { file_path: 'old.ts', old_string: 'a', new_string: 'b' }),
    { kind: 'end', key: 'e1', seq: 4, status: 'completed' },
    { kind: 'user', key: 'u2', text: 'Two', images: [] },
    tool('Edit', { file_path: 'new.ts', old_string: 'a', new_string: 'b\nc' }),
    tool('Edit', { file_path: 'failed.ts', old_string: 'a', new_string: 'b' }, { state: 'failed' }),
    tool('mcp__nexus__createPage', {}, { output: '{"page":{"id":"pag_1","title":"Spend"}}' }),
    tool('shot', {}, { images: [{ type: 'image/png', data: 'AAAA' }] }),
    { kind: 'text', key: 't', text: 'It is ready. Ship it?' },
    { kind: 'end', key: 'e2', seq: 9, status: 'completed' },
  ]
  const made = outcomeOf(rows)
  expect(made.edits.map(({ path }) => path)).toEqual(['new.ts'])
  expect(made.files).toEqual([{ path: 'new.ts', added: 2, removed: 1 }])
  expect(made.pages).toEqual([{ id: 'pag_1', title: 'Spend' }])
  expect(made.picture?.data).toBe('AAAA')
  expect(made).toMatchObject({ says: 'Ship it?', asks: true })
})
