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

describe('running lines across pages', () => {
  type Part = [text: string, top: number, left?: number, em?: number]
  const page = (...parts: Part[]) => ({
    glyphs: parts.flatMap(([text, top, left = 50, em = 10]) => typeset([[text, top, em]], left)),
    height: 800,
  })
  const texts = (at: number, book: ReturnType<typeof from>) =>
    runningLines(at, book).map(([a, b]) => textBetween(book(at).glyphs, a, b))

  const issue = 'PRL 116, 061102 (2016)'
  const title = 'PHYSICAL REVIEW LETTERS'
  const date = '12 FEBRUARY 2016'
  const first = (body: string, ...footer: Part[]) => page(
    ['Selected for a Viewpoint', 8, 250], [issue, 21, 20], [title, 28, 300], ['week ending', 22, 620],
    [date, 34, 610], [body, 300, 20], ...footer,
  )
  const later = (n: number, body = `body text of page ${n}`) => page(
    [issue, 30, 20], [title, 26, 300], ['week ending', 22, 620], [date, 34, 610],
    [body, 300, 20], [`061102-${n + 1}`, 741.5, 380],
  )
  const copyBodies = (a: string, b: string) => {
    const book = from(first(a, ['061102-1', 740, 380]), later(1, b))
    const start = book(0).glyphs.findIndex(({ box }) => box[1] === 300)
    const end = book(1).glyphs.findLastIndex(({ box }) => box[1] === 300)
    return textAcross({ page: 0, glyph: start }, { page: 1, glyph: end }, book)
  }

  it('a journal head of pieces drops on the first page too', () => {
    const cover = first('body text of page 0',
      ['0031-9007=16=116(6)=061102(16)', 740, 20], ['061102-1', 740, 380],
      ['Published by the American Physical Society', 740, 520],
    )
    expect(texts(0, from(cover, later(1), later(2), later(3)))).toEqual([
      `${issue} ${title} week ending ${date}`, '061102-1',
    ])
    expect(copyBodies('body text of page 0', 'body text of page 1')).toBe('body text of page 0 body text of page 1')
  })

  it('pieces merge back into one span so a hyphen still rejoins', () => {
    expect(copyBodies('deep ones gener-', 'alize better')).toBe('deep ones generalize better')
  })

  it('a short piece elsewhere across is not running', () => {
    const book = from(page(['the energy is conserved', 690, 20], ['(3)', 690, 700]), NO_PAGE, page(['(5)', 690, 60]))
    expect(runningLines(0, book)).toEqual([])
  })

  const doi = 'DOI: 10.1371/journal.pmed.0020124'
  it('a float stamp at a different height on each page is running', () => {
    const article = (n: number, ...stamp: Part[]) => page(
      [`body of page ${n}`, 300], ...stamp, ['PLoS Medicine | www.plosmedicine.org', 760, 60],
    )
    const book = from(
      article(0), article(1, [doi + '.t002', 724, 220]), article(2, [doi + '.t003', 729, 40]),
      article(3), article(4, [doi + '.t004', 690, 40]), article(5),
    )
    expect(texts(4, book).join(' ')).toContain(doi + '.t004')
    expect(textAcross({ page: 3, glyph: 0 }, { page: 4, ...all }, book)).toBe('body of page 3 body of page 4')
  })

  it('a figure stamp matches a table stamp by its stem', () => {
    const book = from(NO_PAGE, NO_PAGE, NO_PAGE, page([doi + '.g001', 726, 40]), page([doi + '.t004', 690, 40]))
    expect(texts(3, book)).toEqual([doi + '.g001'])
  })

  it('the article doi without a twin stays', () => {
    const book = from(page([doi, 722, 390]), page([doi + '.t001', 724]), page([doi + '.t002', 729]))
    expect(texts(0, book)).toEqual([])
  })

  it('a short equation number a few points off stays', () => {
    const book = from(NO_PAGE, page(['(3.1)', 700, 500, 6]), page(['(3.2)', 706, 500, 6]))
    expect(texts(1, book)).toEqual([])
  })

  it('a stamp in the middle of a page stays', () => {
    const book = from(page([doi + '.g002', 410]), page([doi + '.g003', 410]))
    expect(texts(0, book)).toEqual([])
  })
})
