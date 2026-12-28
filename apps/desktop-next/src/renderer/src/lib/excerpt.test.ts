import { expect, test } from 'vitest'
import { linesLabel, withExcerpt } from './excerpt'

test('code goes under the draft with its file and lines', () => {
  expect(withExcerpt('Why', { text: 'a()\nb()', label: linesLabel('src/a.ts', 3, 4), language: 'ts' })).toBe('Why\n\nsrc/a.ts:3-4\n```ts\na()\nb()\n```\n\n')
  expect(withExcerpt('', { text: 'x\n', label: linesLabel('a', 1, 1) })).toBe('a:1\n```\nx\n```\n\n')
})

test('text that has a fence gets a longer one, and two excerpts have one empty line between them', () => {
  const once = withExcerpt('', { text: '````md', label: 'a:1' })
  expect(once).toBe('a:1\n`````\n````md\n`````\n\n')
  expect(withExcerpt(once, { text: 'b', label: 'b:1' })).toBe(`${once}b:1\n\`\`\`\nb\n\`\`\`\n\n`)
})
