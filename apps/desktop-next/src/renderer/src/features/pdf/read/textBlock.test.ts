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
