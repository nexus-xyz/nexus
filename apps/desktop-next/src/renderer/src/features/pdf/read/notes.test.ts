import { expect, it } from 'vitest'
import { type Kind, newCard, type Note } from '@shared/pdfNotes'
import { cardPlace } from './cardPlace'
import { flags } from './flags'
import { grouped, inPageOrder, kept, lineOf, markdown } from './notesList'
import { typeset } from './sample'

// The rules are of nexus #2815, #2837, #2894, #2895.

const note = (id: string, kind: Kind, more: Partial<Note> = {}): Note => ({ id, hue: 'apricot', kind, card: kind.kind === 'passage' ? null : { ...newCard(), text: id }, created: 1, edited: 1, ...more })
const spot = (id: string, page: number, y: number, more?: Partial<Note>) => note(id, { kind: 'spot', at: { page, x: 10, y } }, more)
const passage = (id: string, page: number, text: string, more?: Partial<Note>) => note(id, { kind: 'passage', at: { page, x: 10, y: 100 }, text, anchor: { quote: { exact: text, prefix: '', suffix: '' }, position: { page, start: 0 } } }, more)

it('lists by chapter in page order, with those of no page last', () => {
  const all = [note('loose', { kind: 'desk', at: { x: 0, y: 0 } }), spot('late', 9, 5), spot('low', 2, 300), spot('high', 2, 20), spot('front', 1, 1)]
  const outline = [
    { title: 'One', depth: 0, to: { page: 2, down: 0 } },
    { title: 'One point one', depth: 1, to: { page: 3, down: 0 } },
    { title: 'Two', depth: 0, to: { page: 8, down: 0 } },
  ]
  expect(grouped(inPageOrder(all), outline.map((entry) => ({ ...entry, open: false, end: 0 }))).map(({ title, notes }) => [title, notes.map(({ id }) => id)])).toEqual([
    ['Notes', ['front']],
    ['One', ['high', 'low']],
    ['Two', ['late']],
    ['Not on a page', ['loose']],
  ])
})
it('keeps those with the words, in the quote or in the note, and of the colours picked', () => {
  const one = passage('a', 1, 'The Loss falls', { hue: 'mint', card: { ...newCard(), text: 'why?' } })
  expect([kept(one, { words: 'loss', hues: [] }), kept(one, { words: 'WHY', hues: ['mint', 'ice'] }), kept(one, { words: 'loss', hues: ['ice'] }), kept(one, { words: 'gain', hues: [] })]).toEqual([true, true, false, false])
  expect([lineOf(one), lineOf(passage('b', 1, 'a\n b'))]).toEqual([{ text: 'why?', quoted: false }, { text: 'a b', quoted: true }])
})
it('writes Markdown with the quote, the words and where they are, and no heading by accident', () => {
  const groups = [{ title: 'One', notes: [passage('a', 1, 'line one\nline two', { card: { ...newCard(), text: '# mine\n> so' } }), spot('b', 2, 1)] }]
  expect(markdown(groups, { info: { title: 'Small Steps', author: 'Ada Example' }, path: 'x.pdf', labels: undefined })).toBe(
    '# Notes on Small Steps\n\n## One\n\n> line one\n> line two\n\n\\# mine\n\\> so\n\n— Ada Example, Small Steps, p. 1 of the PDF\n\n---\n\nb\n\n— Ada Example, Small Steps, p. 2 of the PDF\n',
  )
})
it('puts a card in the margin beside its passage, and never on it', () => {
  const glyphs = typeset(['a line of words in the middle', 'and one more line of them'], 200)
  const first = glyphs[0]!.box
  const [x, y] = cardPlace({ first: [first[0], first[1], 345, first[3]], bottom: 122, glyphs, page: [612, 792] }, [150, 96])
  expect([first[0] + x >= 345, y]).toEqual([true, 0])
  // No room at the sides: above or below.
  const narrow = cardPlace({ first: [10, 300, 290, 310], bottom: 310, glyphs: [], page: [300, 792] }, [150, 96])
  expect(narrow[1] >= 10 || narrow[1] <= -96).toBe(true)
})
it('flags the notes of pages out of sight at their heights, and joins those with no room', () => {
  const at = (some: Note[]) => flags(some, [5, 6], 800, () => 800).map(({ side, top, notes }) => [side, top, notes.length])
  expect(at([spot('a', 2, 100), spot('b', 5, 100), spot('c', 9, 400), spot('d', 9, 410)])).toEqual([['left', 100, 1], ['right', 400, 1], ['right', 426, 1]])
  expect(at([spot('a', 2, 100), spot('b', 3, 101), spot('c', 4, 102)])).toEqual([['left', 100, 2], ['left', 126, 1]])
  expect(at([spot('off', 2, 100, { lifted: { x: 0, y: 0 } })])).toEqual([])
})
