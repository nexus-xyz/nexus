import { describe, expect, it } from 'vitest'
import { readingOf, within } from '../reading'
import { citation, cited, oneLine, pagesInFile } from './citation'
import { jumped, NO_TRAIL, travelled } from './history'
import { pageTyped, printedLabels } from './labels'
import { type Entry, outlineRows, readOutline, rowOf, sectionAt } from './outline'
import { band, middleCut } from './preview'
import { typeset } from './sample'

// The rules are of nexus #2508, #2510, #2523, #2526, #2533.

describe('printed page numbers', () => {
  const labels = printedLabels(['i', 'ii', '1', '2', 'A-1'], 5)
  it('go to the page as printed, in any case, and with # to the page of the file', () => {
    expect(['1', 'II', 'a-1', '#1', '5', '', 'x'].map((typed) => pageTyped(labels, typed))).toEqual([3, 2, 5, 1, 5, undefined, undefined])
  })
  it('are none where they are not whole', () => {
    expect(printedLabels(['1'], 2)).toBeUndefined()
    expect(printedLabels(['', ''], 2)).toBeUndefined()
  })
})

describe('a citation', () => {
  const labels = printedLabels(['i', '56', '57'], 3)
  const title = 'Understanding Deep Learning: A Tour'
  it('names the author, the short title and the printed page', () => {
    expect(citation({ title, author: 'Simon J. D. Prince' }, '/b/udl.pdf', labels, 2, 2)).toBe('Simon J. D. Prince, Understanding Deep Learning, p. 56')
    expect(citation({ title }, '/b/udl.pdf', labels, 2, 3)).toBe('Understanding Deep Learning, pp. 56–57')
  })
  it('names two authors, and of more the first', () => {
    const by = (author: string) => citation({ title, author }, '', labels, 2, 2).split(', Under')[0]
    expect(['Ada Lovelace and Alan Turing', 'Ada Lovelace; Alan Turing; Kurt Gödel', 'Ada Lovelace, Alan Turing, and Kurt Gödel', 'Prince, Simon'].map(by)).toEqual(['Ada Lovelace and Alan Turing', 'Ada Lovelace et al.', 'Ada Lovelace et al.', 'Prince, Simon'])
  })
  it("has the file's name and page where the file says nothing", () => expect(citation({}, 'docs/my.book.pdf', undefined, 3, 3)).toBe('my.book, p. 3 of the PDF'))
  it('gives an agent both numbers', () => expect(pagesInFile(labels, 2, 3)).toBe('pp. 56–57 (file 2–3)'))
  it('follows the passage on a line of its own', () => expect(cited('We train.', 'Prince, p. 5')).toBe('We train.\n— Prince, p. 5'))
  it('takes no control characters from the file', () => expect([oneLine(' A \n B '), oneLine('a\u0007b'), oneLine(7)]).toEqual(['A B', undefined, undefined]))
})

describe('the way back', () => {
  const at = (page: number) => ({ page, down: 0 })
  it('goes back to where the jump left, and forward again', () => {
    const back = travelled(jumped(NO_TRAIL, at(3)), 'back', at(90))!
    expect(back.to).toEqual(at(3))
    expect(travelled(back.trail, 'forward', at(3))!.to).toEqual(at(90))
    expect(jumped(back.trail, at(4)).forward).toEqual([])
    expect(travelled(NO_TRAIL, 'back', at(1))).toBeUndefined()
  })
  it('keeps a hundred', () => {
    let trail = NO_TRAIL
    for (let page = 1; page <= 120; page++) trail = jumped(trail, at(page))
    expect([trail.back.length, trail.back[0]!.page]).toEqual([100, 21])
  })
})

describe('the contents', () => {
  const item = (title: string, page: number, down = 0, items: object[] = [], count = 0) => ({ title, dest: { page, down }, items, count }) as never
  const read = () => readOutline([item('Preface', 1), item('1 Loss\u0000 functions', 5, 0, [item('1.1 Least squares', 5, 0.5), item('1.2 Recipe', 7)], -2), item('Broken', 0)], async (dest) => ((dest as { page: number }).page ? (dest as never) : undefined))
  it('reads as the file has it, folded as the file says', async () => {
    const entries = await read()
    expect(entries.map(({ title, depth, end, open }) => [title, depth, end, open])).toEqual([['Preface', 0, 1, false], ['1 Loss functions', 0, 4, false], ['1.1 Least squares', 1, 3, false], ['1.2 Recipe', 1, 4, false], ['Broken', 0, 5, false]])
    expect(entries[4]!.to).toBeUndefined()
    expect(outlineRows(entries, new Map(), '').map((row) => row.entry)).toEqual([0, 1, 4])
    expect(outlineRows(entries, new Map([[1, true]]), '')).toHaveLength(5)
  })
  it('knows the section that is read, and shows its parent when it is folded away', async () => {
    const entries = await read()
    expect([{ page: 1, down: 0 }, { page: 5, down: 0.499 }, { page: 6, down: 0 }, { page: 99, down: 0 }].map((spot) => sectionAt(entries, spot))).toEqual([0, 2, 2, 3])
    expect(rowOf(entries, outlineRows(entries, new Map(), ''), 2)).toBe(1)
    expect(sectionAt([], { page: 1, down: 0 })).toBe(-1)
  })
  it('filters to the sections with the words, under their parents', async () => {
    const rows = outlineRows(await read(), new Map(), 'RECIPE')
    expect(rows).toEqual([{ entry: 1, open: true, hit: undefined }, { entry: 3, open: undefined, hit: [4, 10] }])
  })
  it('is no slower for a file that is made to be', async () => {
    const deep = (n: number): object => ({ title: `${n}`, dest: null, items: n ? [deep(n - 1)] : [] })
    expect((await readOutline([deep(100) as never], async () => undefined)) as Entry[]).toHaveLength(24)
  })
})

describe('the place kept for a file', () => {
  it('is whole again, and each damaged part is as usual', () => {
    const kept = { spot: { page: 70, down: 0.25 }, zoom: { scale: 1.5 }, mode: 'book', contents: { open: true, width: 300 }, theme: 'dark' }
    expect(readingOf(kept)).toEqual(kept)
    expect(readingOf({ ...kept, theme: undefined, zoom: { scale: 'x' } })).toEqual({ ...kept, theme: 'light', zoom: 'fit_width' })
    expect(readingOf('x')).toEqual({ spot: { page: 1, down: 0 }, zoom: 'fit_width', mode: 'continuous', contents: { open: false, width: 260 }, theme: 'light' })
    expect(readingOf({ spot: { page: -2, down: 0.5 }, contents: { open: 1, width: 9000 } })).toMatchObject({ spot: { page: 1, down: 0 }, contents: { open: false, width: 480 } })
  })
  it('is the last page of a file that got shorter', () => expect([within({ page: 9, down: 0.5 }, 4), within({ page: 4, down: 0.5 }, 4)]).toEqual([{ page: 4, down: 0 }, { page: 4, down: 0.5 }]))
})

describe('the preview of a link', () => {
  const lines = Array.from({ length: 50 }, (_, n): [string, number] => ['x'.repeat(100), 60 + n * 14])
  const page = { width: 600, height: 800, glyphs: typeset(lines) }
  it('is as wide as the text, from just above where the link lands', () => {
    const [left, top, right, bottom] = band(page, 200)
    expect([left, top, right]).toEqual([42, 194, 558])
    expect(bottom - top).toBeCloseTo(800 * 0.4 * (516 / 600))
  })
  it('moves up at the end of the text, and shows a page with few words across', () => {
    expect(band(page, 740)[3]).toBeCloseTo(60 + 49 * 14 + 9.6 + 8)
    expect(band({ ...page, glyphs: typeset(['Title']) }).slice(0, 3)).toEqual([0, 92, 600])
    expect(band({ ...page, glyphs: [] })).toEqual([0, 0, 600, 320])
  })
  it("shows what is above a figure's caption", () => {
    const figure = { ...page, glyphs: typeset([...lines.slice(0, 5), ['Figure 5.1 The loss', 500], ...lines.slice(40)]) }
    const [, top, , bottom] = band(figure, 500)
    expect(top).toBeLessThan(250)
    expect(bottom).toBeGreaterThan(550)
  })
  it('cuts a long address in its middle', () => expect(middleCut('https://example.com/abcdefghij', 11)).toBe('https…fghij'))
})
