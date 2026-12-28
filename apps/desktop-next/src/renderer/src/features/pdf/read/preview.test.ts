import { expect, it } from 'vitest'
import type { Glyph } from './glyphs'
import { band, captionKind, rowsOf } from './preview'
import { typeset } from './sample'

const page = (glyphs: Glyph[]) => ({ width: 612, height: 792, glyphs })
const prose = 'The method trains the network on many images at once and more'
const cells = 'convolution 7x7/2 112x112x64 1 2.7K 34M'
type Line = [string, number, number?]
const tableRows = (top: number, count: number) => Array.from({ length: count }, (_, i): Line => [cells, top + i * 10, 6])

it('a table anchored above its rows shows down to its caption below', () => {
  const glyphs = typeset([[prose, 60], ...tableRows(100, 6), ['Table 1: A small table of layers.', 180, 9], [prose, 220]])
  const [, top, , bottom] = band(page(glyphs), 98)
  expect(top).toBeLessThanOrEqual(100)
  expect(bottom).toBeGreaterThanOrEqual(180 + 9 * 0.96)
  expect(bottom).toBeLessThanOrEqual(180 + 9 * 0.96 + 8 + 0.01)
})

it('a table whose caption is on top shows the rows under it', () => {
  const glyphs = typeset([['Table 1: A small table of layers.', 100, 9], ...tableRows(120, 9), [prose, 240], [prose, 252]])
  const [, top, , bottom] = band(page(glyphs), 98)
  expect(top).toBeLessThanOrEqual(100)
  expect(top).toBeGreaterThanOrEqual(100 - 6 - 0.01)
  expect(bottom).toBeGreaterThanOrEqual(200 + 6 * 0.96)
})

it('a table whose caption is on top ends at its last row', () => {
  const rows: Line[] = [['A', 120], ['B', 132], ['C', 144], ['D', 156]]
  const glyphs = [
    ...typeset([['Table 1: Scores', 100], ...rows, [prose, 200], [prose, 212]]),
    ...typeset(rows, 250)
  ]
  const bottom = band(page(glyphs), 114)[3]
  expect(bottom).toBeGreaterThan(156 + 10 * 0.96)
  expect(bottom).toBeLessThan(200)
})

it('prose at the table row pitch stops the preview', () => {
  const glyphs = typeset([['Table 1: Scores', 100], ['A', 120], ['B', 132], [prose, 144], [prose, 156]])
  const bottom = band(page(glyphs), 114)[3]
  expect(bottom).toBeGreaterThan(132 + 10 * 0.96)
  expect(bottom).toBeLessThanOrEqual(144)
})

it('a gap after the table excludes a short heading', () => {
  const glyphs = typeset([['Table 1: Scores', 100], ['A', 120], ['B', 132], ['C', 144], ['Results', 164]])
  const bottom = band(page(glyphs), 114)[3]
  expect(bottom).toBeGreaterThan(144 + 10 * 0.96)
  expect(bottom).toBeLessThan(164)
})

it('an upper-case figure caption far below the landing is in the band', () => {
  const glyphs = typeset([
    ['PRL 116, 061102 (2016)', 30, 9],
    ['FIG. 2. The signal seen by both detectors over time.', 500, 9],
    ['A second caption line of the figure.', 511, 9],
    [prose, 560]
  ])
  const [, top, , bottom] = band(page(glyphs), 108)
  expect(top).toBeLessThanOrEqual(108 - 6 + 0.01)
  expect(bottom).toBeGreaterThanOrEqual(511 + 9 * 0.96)
  expect(bottom).toBeLessThan(560)
})

it("a one-column figure finds its caption past the other column's prose", () => {
  const left = typeset([['Figure 3: A one-column figure.', 370, 9]], 72)
  const right = typeset(Array.from({ length: 25 }, (_, i): Line => [prose.slice(0, 44), 100 + i * 12]), 320)
  expect(band(page([...left, ...right]), 108)[3]).toBeGreaterThanOrEqual(370 + 9 * 0.96)
})

it('a link to a heading above paragraphs keeps the plain band', () => {
  const glyphs = typeset([
    ['2. Method', 90, 12], [prose, 110], [prose, 122], [prose, 134], [prose, 146],
    [prose, 400], [prose, 500], ['Figure 4: A later figure.', 660, 9], [prose, 700]
  ])
  const [, top, , bottom] = band(page(glyphs), 88)
  expect(bottom).toBeLessThan(660)
  expect(top).toBe(88 - 6)
})

it('a table caption set above its rows with the link under it is in the band', () => {
  const glyphs = typeset([
    ['Table 4.3: A wide table with invented data about three people.', 80, 7],
    ['caption also extends into the margin.', 89.6, 7],
    ...tableRows(112, 4), [prose, 190]
  ])
  const [, top, , bottom] = band(page(glyphs), 89.6 + 7 * 0.96 + 6)
  expect(top).toBeLessThanOrEqual(80)
  expect(top).toBeGreaterThanOrEqual(80 - 6 - 0.01)
  expect(bottom).toBeGreaterThanOrEqual(142 + 6 * 0.96)
})

it('a section link under a figure caption keeps the plain band', () => {
  const glyphs = typeset([['Figure 2: A plot of the runs.', 100, 9], ['3 Results', 118, 12], [prose, 140], [prose, 152], [prose, 600]])
  const lands = 100 + 9 * 0.96 + 4
  expect(band(page(glyphs), lands)[1]).toBe(lands - 6)
})

it('captionKind reads figure and table labels', () => {
  for (const label of ['Figure 3: GoogLeNet network', 'Fig. 3', 'Fig.3 shows', 'FIG. 1. The gravitational', 'Figure 5.1 A shallow network']) {
    expect(captionKind(label)).toBe('figure')
  }
  for (const label of ['Table 1: GoogLeNet', 'TABLE I. Source parameters', 'Table IV']) expect(captionKind(label)).toBe('table')
  for (const label of ['Figures 3 and 4 show', 'Table of contents', 'Figure: none', 'Fig', 'Tabletop 3', '']) expect(captionKind(label)).toBeUndefined()
})

it('rowsOf splits two columns at one height', () => {
  const glyphs = [...typeset([['left', 100]], 72), ...typeset([['right', 100]], 320), ...typeset([['!', 102]], 92)]
  expect(rowsOf(glyphs).map((row) => row.text)).toEqual(['left!', 'right'])
})

it('band is quick on a dense page', () => {
  const lines = Array.from({ length: 200 }, (_, i): Line => ['x'.repeat(100), i * 3.5, 6])
  const dense = page(typeset([...lines, ['Table 1: Layers', 710, 9]]))
  // The least of five runs: a busy CI runner can stall any one of them.
  let least = Number.POSITIVE_INFINITY
  for (let run = 0; run < 5; run++) {
    const start = performance.now()
    band(dense, 0)
    least = Math.min(least, performance.now() - start)
  }
  expect(least).toBeLessThan(20)
})
