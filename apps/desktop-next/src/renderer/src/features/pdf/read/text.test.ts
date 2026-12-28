import { describe, expect, it } from 'vitest'
import { pageText } from './glyphs'
import { sheet, typeset } from './sample'
import { glyphAt, lineBoxes, NO_PAGE, runningLines, spanOn, textAcross, textBetween } from './text'

// The rules are of nexus #2515, #2523, #2919.

const all = { glyph: Infinity }
const from = (...pages: ReturnType<typeof sheet>[]) => (page: number) => pages[page] ?? NO_PAGE

describe('a page', () => {
  const glyphs = typeset(['the quick', 'brown fox'])
  it('finds the letter under a point, else the nearest on its line', () => {
    expect(glyphAt(glyphs, 52, 104)).toBe(0)
    expect(glyphAt(glyphs, 400, 104)).toBe(8)
    expect(glyphAt(glyphs, 0, 116)).toBe(9)
  })
  it('reads word and line breaks as one space', () => expect(textBetween(glyphs, 0, 17)).toBe('the quick brown fox'))
  it('tints one box a line, without the space at its end', () => {
    expect(lineBoxes(typeset(['the quick ', 'brown fox']), 4, 18)).toEqual([[70, 100, 95, 109.6], [50, 112, 95, 121.6]])
  })
  it('takes an accent that is drawn by itself into its line', () => {
    const one = typeset(['facade'])
    const cedilla = { text: '¸', em: 10, box: [61, 106.5, 64, 109] as const }
    expect(lineBoxes([...one.slice(0, 3), cedilla, ...one.slice(3)], 0, 6)).toHaveLength(1)
  })
})

describe('pdf.js', () => {
  it('gives each letter its share of the run, and leaves out what has no words, as its text layer does', () => {
    const run = (str: string, x: number, y: number) => ({ str, dir: 'ltr', transform: [10, 0, 0, 10, x, y], width: str.length * 6, height: 10, fontName: 'f', hasEOL: false })
    const page = pageText({ items: [run('ab', 30, 700), run('', 42, 700), run('c', 30, 688)], styles: { f: { ascent: 0.9, descent: -0.2, vertical: false, fontFamily: 'serif' } }, lang: null }, { width: 600, height: 800, transform: [1, 0, 0, -1, 0, 800] }, (letter) => (letter === 'a' ? 1 : 2))
    expect(page.runs).toEqual([{ first: 0, offsets: [0, 1] }, { first: 2, offsets: [0] }])
    expect(page.glyphs.map(({ box }) => box.map(Math.round))).toEqual([[30, 93, 34, 102], [34, 93, 42, 102], [30, 105, 36, 114]])
  })
})

describe('across pages', () => {
  it('takes the tail of one page, the whole next, and the head of the last', () => {
    const pages = from(sheet('one two'), sheet('three'), sheet('four five'))
    expect(textAcross({ page: 0, glyph: 4 }, { page: 2, glyph: 3 }, pages)).toBe('two three four')
    // Dragged upwards it reads the same.
    expect(textAcross({ page: 2, glyph: 3 }, { page: 0, glyph: 4 }, pages)).toBe('two three four')
    expect(spanOn({ page: 0, glyph: 4 }, { page: 2, glyph: 3 }, 1, 5)).toEqual([0, 4])
  })
  it('makes a word whole that a hyphen broke at the page end', () => {
    expect(textAcross({ page: 0, glyph: 0 }, { page: 1, ...all }, from(sheet('a deep net-'), sheet('work learns')))).toBe('a deep network learns')
  })
  it('keeps the hyphen of a name, and of a word that does not go on', () => {
    expect(textAcross({ page: 0, glyph: 0 }, { page: 1, ...all }, from(sheet('Jean-'), sheet('Paul said')))).toBe('Jean- Paul said')
  })

  const book = from(
    sheet(['12 Chapter 1', 40], 'we train the net-', ['12', 760]),
    sheet(['13 Chapter 1', 40], 'work with a loss', ['13', 760]),
    sheet(['14 Chapter 1', 40], 'and stop', ['14', 760]),
  )
  it('leaves out the running header and footer in between, numbers aside, and joins past them', () => {
    expect(textAcross({ page: 0, glyph: 12 }, { page: 2, glyph: 19 }, book)).toBe('we train the network with a loss and stop')
  })
  it('knows a running line only when a page around has it', () => {
    expect(runningLines(0, book)).toHaveLength(2)
    expect(runningLines(0, from(sheet(['Alone', 40], 'text'), sheet('other')))).toEqual([])
  })
  it('still copies a header that is selected on its own page', () => expect(textAcross({ page: 1, glyph: 0 }, { page: 1, glyph: 11 }, book)).toBe('13 Chapter 1'))
  it('goes on past a figure and its caption at the top of the next page', () => {
    const pages = from(sheet('a net-'), sheet(['Figure 2.1 Some plot', 60, 8], ['of a loss', 70, 8], ['work learns', 100]))
    expect(textAcross({ page: 0, glyph: 0 }, { page: 1, ...all }, pages)).toBe('a network Figure 2.1 Some plot of a loss learns')
  })
})
