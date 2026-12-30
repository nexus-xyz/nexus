import { expect, it } from 'vitest'
import { mergeText } from './mergeText'

it('takes the side that changed when only one did', () => {
  expect(mergeText('a\nb\n', 'a\nb\n', 'a\nc\n')).toBe('a\nc\n')
  expect(mergeText('a\nb\n', 'a\nX\n', 'a\nb\n')).toBe('a\nX\n')
  expect(mergeText('a\n', 'same\n', 'same\n')).toBe('same\n')
})
it('keeps changes to different lines, and to different characters of one line', () => {
  expect(mergeText('one\ntwo\nthree\nfour\n', 'ONE\ntwo\nthree\nfour\n', 'one\ntwo\nthree\nFOUR\nfive\n')).toBe('ONE\ntwo\nthree\nFOUR\nfive\n')
  expect(mergeText('<h1 class="t">Q3 plan</h1>\n', '<h1 class="t">Q3 plan now</h1>\n', '<h1 class="t big">Q3 plan</h1>\n')).toBe('<h1 class="t big">Q3 plan now</h1>\n')
})
it("keeps the person's words where both changed the same ones", () => {
  expect(mergeText('<p>old</p>\n', '<p>mine</p>\n', '<p>theirs</p>\n')).toBe('<p>mine</p>\n')
})
it('has a line once that both put in, and merging again changes nothing', () => {
  expect(mergeText('a\nb\n', 'a\nnew\nb\n', 'a\nnew\nb\nc\n')).toBe('a\nnew\nb\nc\n')
  const base = '<section>\n  <h1>Title</h1>\n  <p>Body</p>\n</section>\n'
  const ours = '<section>\n  <h1>Title, edited</h1>\n  <p>Body</p>\n</section>\n'
  const merged = mergeText(base, ours, '<section data-id="L1">\n  <h1>Title</h1>\n  <p>Body copy</p>\n</section>\n<section></section>\n')
  expect(merged).toBe('<section data-id="L1">\n  <h1>Title, edited</h1>\n  <p>Body copy</p>\n</section>\n<section></section>\n')
  expect(mergeText(base, ours, merged)).toBe(merged)
})
it('keeps one word in a page that an agent wrote anew in 4,000 lines', () => {
  const lines = (word: string) => Array.from({ length: 6000 }, (_, at) => (at % 3 ? `${word} ${at}` : `kept ${at}`)).join('\n')
  const ours = lines('old').replace('kept 3000', 'kept 3000, mine')
  expect(mergeText(lines('old'), ours, lines('new'))).toBe(lines('new').replace('kept 3000', 'kept 3000, mine'))
})
