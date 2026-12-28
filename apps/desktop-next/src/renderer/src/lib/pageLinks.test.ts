import { expect, test } from 'vitest'
import { pageLink } from './pageLinks'

test('knows the page viewer links, and no other', () => {
  expect(pageLink('https://nexus.inc/app/acme/pages/pag_x1-y')).toBe('pag_x1-y')
  expect(pageLink('https://nexus.inc/a/pag_q/')).toBe('pag_q')
  expect(pageLink('http://localhost:3000/app?next=%2Fpages%2Fpag_q')).toBe('pag_q')
  expect(pageLink('https://nexus.inc/app/acme/pages/art_1')).toBeUndefined()
  expect(pageLink('https://u:p@example.com/app/acme/pages/pag_x')).toBeUndefined()
  expect(pageLink('https://example.com/docs')).toBeUndefined()
})
