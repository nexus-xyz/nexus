import { expect, it } from 'vitest'
import type { Glyph } from './glyphs'
import { between, fitted, type Pose, textBlock, zoomOfWheel } from './textBlock'

// The rules are of nexus #2967.

const line = (x: number, y: number, letters: number, em = 10): Glyph[] => Array.from({ length: letters }, (_, n) => ({ text: 'a', em, box: [x + (n * em) / 2, y, x + ((n + 1) * em) / 2, y + em] }))
const page = [...line(50, 20, 20, 20), ...[60, 74, 88].flatMap((y) => [...line(50, y, 40), ...line(290, y, 40)]), ...line(50, 105, 30)]

it('is the paragraph and its neighbours in one column, without the heading and the other column', () => {
  expect(textBlock(page, 100, 80)).toEqual([50, 60, 250, 115])
  expect(textBlock(page, 300, 80)).toEqual([290, 60, 490, 98])
  expect(textBlock(page, 60, 30)).toEqual([50, 20, 250, 40])
})
it('finds a block near the pointer, and none far from words', () => {
  expect(textBlock(page, 40, 80)).toEqual([50, 60, 250, 115])
  expect(textBlock(page, 400, 500)).toBeUndefined()
  expect(textBlock([], 1, 1)).toBeUndefined()
})

const here: Pose = { page: 3, scale: 1, at: [100, 80], shown: [120, 300] }
it('shows a block across the view: in the middle if it fits, else with its line where it was', () => {
  expect(fitted(here, [50, 60, 250, 115], [624, 500])).toEqual({ page: 3, scale: 3, at: [150, 87.5], shown: [312, 250] })
  expect(fitted(here, [50, 60, 250, 900], [624, 500])).toMatchObject({ scale: 3, at: [150, 80], shown: [312, 300] })
  expect(fitted(here, [50, 60, 70, 70], [624, 500]).scale).toBe(4)
  expect(fitted(here, undefined, [624, 500])).toEqual({ ...here, scale: 2 })
})
it('moves evenly between two places', () => {
  expect(between(here, { ...here, scale: 4, shown: [0, 0] }, 0.5)).toMatchObject({ scale: 2, shown: [60, 150] })
})
it('zooms a tenth for each notch of a mouse, and with the fingers on a trackpad', () => {
  expect(zoomOfWheel({ deltaY: -120, deltaMode: 0 })).toBeCloseTo(1.1)
  expect(zoomOfWheel({ deltaY: 3, deltaMode: 1 })).toBeCloseTo(1 / 1.1)
  expect(zoomOfWheel({ deltaY: -10, deltaMode: 0 })).toBeCloseTo(Math.exp(0.1))
})

/** `n` words of one line from `x0` to `x1` at `top`, 4 points apart, in type `em` tall. */
const words = (top: number, x0: number, x1: number, n: number, em: number): Glyph[] => {
  const width = (x1 - x0 - 4 * (n - 1)) / n
  return Array.from({ length: n }, (_, i) => ({ text: 'word', em, box: [x0 + i * (width + 4), top, x0 + i * (width + 4) + width, top + em] as const }))
}
/** A web-export page: 18 pt body wrapping round a photo whose 14 pt callout stands to its right, then full-width lines. */
const wrapped = (): Glyph[] => [
  ...[100, 124, 148, 172, 202, 226].flatMap((top) => words(top, 100, 440, 6, 18)),
  ...[130, 147, 164].flatMap((top) => words(top, 459, 899, 7, 14)),
  ...[250, 274].flatMap((top) => words(top, 100, 921, 12, 18)),
]
it('a paragraph beside a callout zooms to its text and not over the callout', () => {
  expect(textBlock(wrapped(), 270, 157)).toEqual([100, 100, 440, 244])
  expect(textBlock(wrapped(), 600, 150)).toEqual([459, 130, 899, 178])
})
it('a full-width paragraph below a callout stops where the callout begins', () => {
  expect(textBlock(wrapped(), 500, 259)).toEqual([100, 202, 921, 292])
})
it('a line spanning both columns does not join one column to the other', () => {
  const g = [...[100, 112, 124, 136].flatMap((top) => [...words(top, 50, 250, 4, 10), ...words(top, 300, 500, 4, 10)]), ...words(148, 50, 500, 8, 10)]
  expect(textBlock(g, 120, 118)).toEqual([50, 100, 250, 146])
  expect(textBlock(g, 400, 118)).toEqual([300, 100, 500, 146])
  expect(textBlock(g, 275, 153)).toEqual([50, 148, 500, 158])
})
it('a wide line reaching into the margin does not pull in the margin note', () => {
  const plain = [...[0, 12, 24, 36, 48].flatMap((top) => words(top, 150, 450, 6, 10)), ...words(12, 40, 95, 2, 8), ...words(22, 40, 95, 2, 8)]
  expect(textBlock([...plain, ...words(60, 40, 450, 8, 10)], 300, 30)).toEqual([150, 0, 450, 58])
  expect(textBlock(plain, 300, 30)).toEqual([150, 0, 450, 58])
})
it('is quick on a dense page', () => {
  const g = Array.from({ length: 200 }, (_, row) => {
    const top = 12 * row
    if (row % 10 === 9) return words(top, 50, 500, 100, 10)
    return [...words(top, 50, 250, 50, 10), ...words(top, 300, 500, 50, 10)]
  }).flat()
  const start = performance.now()
  for (let n = 0; n < 10; n++) expect(textBlock(g, 120, 1200)).toBeDefined()
  expect((performance.now() - start) / 10).toBeLessThan(50)
})
