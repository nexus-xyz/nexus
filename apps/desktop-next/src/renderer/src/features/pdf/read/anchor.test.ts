import { expect, it } from 'vitest'
import { DocText, type Located, type TextAnchor } from './anchor'

// The rules are of nexus #2796, #2919.

const doc = (...pages: string[]) => new DocText(pages.map((text) => ({ text, lead: { kind: 'new' } as const })))
function anchorOf(on: DocText, page: number, words: string): TextAnchor {
  const at = on.page(page).indexOf(words)
  return on.anchor([page, at], [page, at + words.length])!
}
const textOf = (on: DocText, located?: Located) => located && on.pagesOf(located).map(({ page, from, to }) => on.page(page).slice(from, to))

it('keeps the words, what is around them, and where they start in bytes, as today’s app does', () => {
  const on = doc('the café is σ open and the loss is small')
  expect(anchorOf(on, 1, 'open')).toEqual({ quote: { exact: 'open', prefix: 'the café is σ ', suffix: ' and the loss is small' }, position: { page: 1, start: 16 } })
  expect(on.locate(anchorOf(on, 1, 'open'), 'position')).toMatchObject({ start: [1, 14], end: [1, 18], found: 'position' })
})
it('finds a passage whose page moved, by its words', () => {
  const before = doc('intro', 'we train the network with a loss')
  const now = doc('a new page', 'intro', 'we train the network with a loss')
  expect(now.locate(anchorOf(before, 2, 'the network'))).toMatchObject({ start: [3, 9], found: 'quote' })
})
it('of two places with the same words, takes the one with the same words around', () => {
  const before = doc('red square and then blue square here')
  const at = before.page(1).lastIndexOf('square')
  const now = doc('something new. red square and then blue square here')
  expect(now.locate(before.anchor([1, at], [1, at + 6])!)?.start).toEqual([1, 40])
})
it('finds a passage with a word changed, near and far', () => {
  const quote = 'the model learns to predict the next token from all the ones before'
  const now = doc('x'.repeat(9000), 'here the model learns to guess the next token from all the ones before it')
  const found = now.locate(anchorOf(doc('intro', `here ${quote} it`), 2, quote))
  expect(found).toMatchObject({ found: 'near' })
  expect(textOf(now, found)).toEqual([quote.replace('predict', 'guess')])
})
it('finds a passage that changed all over, around where it was', () => {
  const now = doc('intro here thx modxl leaxns to prxdict thx nexx tokxn frxm the ones')
  expect(now.locate(anchorOf(doc('intro here the model learns to predict the next token from the ones'), 1, 'the model learns to predict the next token'))).toMatchObject({ found: 'near', start: [1, 11] })
})
it('leaves a passage whose words are gone without a place, and a short one that is not there as it was', () => {
  const now = doc('nothing of that kind is left on this page at all')
  expect(now.locate(anchorOf(doc('we train the network with a loss'), 1, 'train the network'))).toBeUndefined()
  expect(doc('the loos is').locate(anchorOf(doc('the loss is'), 1, 'loss'))).toBeUndefined()
  expect(doc('').locate(anchorOf(doc('the loss is'), 1, 'loss'))).toBeUndefined()
})
it('finds a long passage by its head and tail after an edit in its middle', () => {
  const words = (from: number, to: number) => Array.from({ length: to - from }, (_, n) => `word${from + n}`).join(' ')
  const before = doc(`${words(0, 20)} ${words(20, 100)} ${words(100, 120)}`)
  const now = doc(`${words(0, 20)} ${words(20, 50)} and a new sentence ${words(50, 100)} ${words(100, 120)}`)
  const [text] = textOf(now, now.locate(anchorOf(before, 1, words(20, 100))))!
  expect([text!.startsWith('word20 '), text!.endsWith(' word99')]).toEqual([true, true])
})
it('covers the end of one page and the start of the next', () => {
  const on = doc('we train the', 'network with a loss')
  const anchor = on.anchor([1, 9], [2, 7])!
  expect(anchor.quote.exact).toBe('the network')
  expect(textOf(on, on.locate(anchor))).toEqual(['the', 'network'])
  expect(on.anchor([1, 3], [1, 3])).toBeUndefined()
  expect(on.anchor([9, 0], [9, 3])).toBeUndefined()
})

const broke = (first: boolean) => new DocText([{ text: 'models that gener-', lead: { kind: 'new' } }, { text: first ? 'alize well' : '12 chapter alize well', lead: { kind: 'word', word: 'alize', first } }])
it('reads a word whole that a page end broke, and marks it on both pages', () => {
  for (const first of [true, false]) {
    const on = broke(first)
    const anchor = on.anchor([1, 7], [1, 18])!
    expect(anchor.quote.exact).toBe(first ? 'that gener' : 'that generalize')
    expect(on.pagesOf(on.locate(anchor)!)).toEqual([{ page: 1, from: 7, to: 18 }])
  }
  // One kept before words were made whole.
  const old = { quote: { exact: 'that gener- alize well', prefix: 'models ', suffix: '' }, position: { page: 1, start: 7 } }
  expect(broke(true).locate(old)).toMatchObject({ start: [1, 7], end: [2, 10], found: 'position' })
})
it('works on some of the pages alone', () => {
  const some = new DocText([{ text: 'we train the network', lead: { kind: 'new' } }], 7)
  expect(some.locate(anchorOf(some, 7, 'train'), 'position')?.start).toEqual([7, 3])
})
