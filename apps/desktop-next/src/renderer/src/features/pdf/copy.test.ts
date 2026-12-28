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

it('takes the nearest of its own colours, and the letters whose middle is covered', () => {
  expect([nearest([255, 255, 0]), nearest([0, 200, 255]), nearest(null)]).toEqual(['apricot', 'ice', 'apricot'])
  const glyph = (text: string, x: number) => ({ text, box: [x, 0, x + 10, 10] as const, origin: [x, 10] as const, font: '' })
  const glyphs = ['a', 'b', ' ', 'c', 'd'].map((text, n) => glyph(text, n * 10)) as never
  expect(glyphsUnder(glyphs, [[8, 0, 36, 10]])).toEqual([1, 3])
  expect(glyphsUnder(glyphs, [[0, 40, 90, 50]])).toBeUndefined()
})
it('offers no mark that is empty', () => {
  const view = { convertToViewportPoint: (x: number, y: number) => [x, y] }
  const told = { id: '1R', rect: [0, 0, 1, 1] }
  expect(['Highlight', 'Ink', 'Text', 'FreeText'].map((subtype) => markOf({ ...told, subtype }, 1, view))).toEqual([undefined, undefined, undefined, undefined])
})
