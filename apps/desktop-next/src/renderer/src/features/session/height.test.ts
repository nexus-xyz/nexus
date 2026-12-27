import { expect, it } from 'vitest'
import { heightOf, proseHeight } from './height'

it.each([
  ['one line', 'Done.', 22],
  ['two paragraphs', 'Done.\n\nIt works.', 56],
  ['a paragraph that wraps', 'word '.repeat(60), 66],
  ['a list', '- one\n- two\n- three', 74],
  ['code, whose lines never wrap', `\`\`\`ts\n${'x'.repeat(400)}\ny\n\`\`\``, 62],
  ['code in a longer fence', '````md\n```\na\n```\n````', 82],
  ['a table', '| a | b |\n| --- | --- |\n| 1 | 2 |', 66],
  ['nothing', '', 22],
])('says how tall %s is', (_, text, height) => {
  expect(proseHeight(text, 720)).toBe(height)
})

it('is lower in a wide column, and works a row out once for each width', () => {
  const row = { kind: 'text', key: 'a', text: 'word '.repeat(200) } as const
  const narrow = heightOf(row, 300)
  expect(heightOf(row, 720)).toBeLessThan(narrow)
  expect(heightOf(row, 300)).toBe(narrow)
})

it('cuts a long message of the person as the page does', () => {
  const said = (text: string) => heightOf({ kind: 'user', key: 'u', text, images: [] }, 720)
  expect(said('a\n'.repeat(100))).toBe(320 + 32 + 24)
  expect(said('Hi')).toBe(62)
})
