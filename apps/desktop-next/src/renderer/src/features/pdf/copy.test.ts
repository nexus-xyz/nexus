// @vitest-environment node
import { expect, it, vi } from 'vitest'
import { getDocument } from 'pdfjs-dist/legacy/build/pdf.mjs'
import type { Card, Note, Pair } from '@shared/pdfNotes'
import { withMarks, type Written } from './copy'
import { glyphsUnder, markOf, marksIn, nearest, type OtherMark, sameNote } from './read/marks'

const open = (bytes: Uint8Array) => {
  const task = getDocument({ data: bytes.slice(), verbosity: 0 })
  return { pdf: task.promise, close: () => void task.destroy() }
}
vi.mock('./file', () => ({ openPdf: (bytes: Uint8Array) => open(bytes) }))

// The page's types do not reach the fakes.
const { bookOf } = await vi.importActual<{ bookOf(pages: number, marked?: boolean): string }>('../../../../../dev/fake/pdf')
const book = (marked: boolean) => Uint8Array.from(atob(bookOf(4, marked)), (letter) => letter.charCodeAt(0))
const marksOf = async (bytes: Uint8Array) => {
  const { pdf, close } = open(bytes)
  const marks = await marksIn(await pdf)
  close()
  return marks
}
const strokes: Pair[][] = [[[80, 200], [120, 210], [160, 195]], [[80, 240], [90, 250]]]
const written: Written[] = [
  { kind: 'highlight', page: 3, hue: 'mint', boxes: [[72, 100, 300, 114], [72, 116, 200, 130]], words: 'Åsa → check π' },
  { kind: 'ink', page: 2, hue: 'ice', width: 1.5, strokes },
]

it('writes notes into a copy that reads back as they were', async () => {
  const bytes = book(false)
  const copy = await withMarks(bytes, written)
  // What the file had is there, byte for byte, and the notes after it.
  expect(copy.subarray(0, bytes.length).every((byte, n) => byte === bytes[n])).toBe(true)
  const [ink, highlight] = await marksOf(copy)
  expect(highlight).toMatchObject({ kind: 'highlight', page: 3, hue: 'mint', words: 'Åsa → check π' })
  expect((highlight as OtherMark & { kind: 'highlight' }).boxes.map((box) => box.map(Math.round))).toEqual([[72, 100, 300, 114], [72, 116, 200, 130]])
  expect(ink).toMatchObject({ kind: 'ink', page: 2, width: 1.5 })
  expect((ink as OtherMark & { kind: 'ink' }).strokes[0]![0]!.map(Math.round)).toEqual([80, 200])
})
it('keeps marks of other apps in the copy', async () => {
  expect(await marksOf(await withMarks(book(true), written))).toHaveLength(4 + 2)
})

it('finds what other apps marked, and leaves shapes alone', async () => {
  const marks = await marksOf(book(true))
  expect(marks.map(({ kind, page, hue, words }) => [kind, page, hue, words])).toEqual([
    ['highlight', 3, 'ice', 'Ask about this'],
    ['card', 3, 'mint', 'Read again before Monday'],
    ['card', 3, 'apricot', 'A comment'],
    ['ink', 3, 'mint', ''],
  ])
  expect(marks[0]!.edited).toBe(Date.UTC(2026, 2, 4, 5, 6, 7) / 1000)
  expect(marks[3]).toMatchObject({ width: 2 })
  // The same names each time, so that nothing is offered twice.
  expect((await marksOf(book(true))).map(({ id }) => id)).toEqual(marks.map(({ id }) => id))
  expect(new Set(marks.map(({ id }) => id)).size).toBe(4)
})

it('knows a note that this app wrote into a copy', async () => {
  const card: Card = { text: 'x', offset: [0, 0], size: [150, 96], ink: { width: 1.5, strokes: [] } }
  const note = (kind: Note['kind'], own: Card | null = null): Note => ({ id: 'a', hue: 'mint', kind, card: own, created: 1, edited: 1 })
  const [ink, highlight] = await marksOf(await withMarks(book(false), written))
  const passage = (x: number, y: number) => note({ kind: 'passage', anchor: { quote: { exact: '', prefix: '', suffix: '' }, position: { page: 2, start: 0 } }, at: { page: 3, x, y }, text: '' })
  expect(sameNote(passage(72, 100), highlight!)).toBe(true)
  expect(sameNote(passage(72, 140), highlight!)).toBe(false)
  expect(sameNote(note({ kind: 'ink', page: 2, ink: { width: 1.5, strokes } }), ink!)).toBe(true)
  expect(sameNote(note({ kind: 'spot', at: { page: 3, x: 72, y: 100 } }, card), highlight!)).toBe(false)
})

it('takes the nearest of its own colours, and the letters a highlight covers', () => {
  expect([nearest([255, 255, 0]), nearest([0, 200, 255]), nearest(null)]).toEqual(['apricot', 'ice', 'apricot'])
  const glyph = (text: string, x: number, right = x + 10) => ({ text, em: 10, box: [x, 0, right, 10] as const })
  const glyphs = ['a', 'b', ' ', 'c', 'd'].map((text, n) => glyph(text, n * 10))
  expect(glyphsUnder(glyphs, [[12, 0, 36, 10]])).toEqual([1, 3])
  expect(glyphsUnder(glyphs, [[8, 0, 36, 10]])).toEqual([0, 3])
  expect(glyphsUnder(glyphs, [[0, 40, 90, 50]])).toBeUndefined()
  expect(glyphsUnder([glyph('a', 0), glyph('b', 14)], [[0, 0, 16, 10]])).toEqual([0, 0])

  const word = [...'special'].map((text, n) => glyph(text, 124 + n * 4.2, 128.2 + n * 4.2))
  const line = [glyph('e', 115, 120), glyph(' ', 120, 124), ...word, glyph(' ', 153.4, 156), glyph('r', 156, 160)]
  expect(glyphsUnder(line, [[124.5, 0, 151.6, 10]])).toEqual([2, 8])
  expect(glyphsUnder(line, [[124.5, 0, 151, 10]])).toEqual([2, 8])
})
it('offers no mark that is empty', () => {
  const view = { convertToViewportPoint: (x: number, y: number) => [x, y] }
  const told = { id: '1R', rect: [0, 0, 1, 1] }
  expect(['Highlight', 'Ink', 'Text', 'FreeText'].map((subtype) => markOf({ ...told, subtype }, 1, view))).toEqual([undefined, undefined, undefined, undefined])
})

it('saves both ends of a highlight with more corners than one call can take', async () => {
  const boxes = Array.from({ length: 200_000 }, (_, i) => [i % 300, 10, i % 300 + 1, 11] as const)
  const bytes = await withMarks(book(false), [{ kind: 'highlight', page: 1, hue: 'ice', boxes }])
  const [mark] = await marksOf(bytes)
  if (mark?.kind !== 'highlight') throw new Error('Missing highlight')
  expect(mark.boxes).toHaveLength(boxes.length)
  expect(mark.boxes.at(-1)).toEqual(boxes.at(-1))
})
