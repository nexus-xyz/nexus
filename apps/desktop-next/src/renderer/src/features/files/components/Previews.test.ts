import { expect, test } from 'vitest'
import { linked } from './Previews'

test('a link to a name with a % of its own points at that file', () => {
  expect(linked('docs/a.md', '100%.md')).toBe('docs/100%.md')
  expect(linked('docs/a.md', '../b c.md')).toBe('b c.md')
})
