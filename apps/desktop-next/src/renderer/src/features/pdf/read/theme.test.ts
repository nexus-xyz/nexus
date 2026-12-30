import { expect, it } from 'vitest'
import { contrast, INK, oklab, PAPER, recolour, rgbOf, themed } from './theme'

// The rules are of nexus #2546, #2913.

const near = (a: readonly number[], b: readonly number[], by = 1 / 255) => a.forEach((value, n) => expect(Math.abs(value - b[n]!)).toBeLessThan(by))
const light = (rgb: readonly number[]) => oklab(rgb as never)[0]

it('makes white the paper and black the ink, and leaves Light as it is drawn', () => {
  for (const theme of ['sepia', 'dark'] as const) {
    near(themed(theme, [1, 1, 1]), rgbOf(PAPER[theme]))
    near(themed(theme, [0, 0, 0]), rgbOf(INK[theme]))
    expect(contrast(rgbOf(PAPER[theme]), rgbOf(INK[theme]))).toBeGreaterThan(7)
  }
  near(themed('light', [0.2, 0.4, 0.9]), [0.2, 0.4, 0.9])
})
it('keeps red red and blue blue', () => {
  for (const theme of ['sepia', 'dark'] as const) {
    const [r, g, b] = themed(theme, [0.85, 0.1, 0.1])
    expect(r).toBeGreaterThan(Math.max(g, b) + 0.2)
    const blue = themed(theme, [0.1, 0.2, 0.85])
    expect(blue[2]).toBeGreaterThan(blue[0] + 0.1)
  }
})
it('leaves a pale fill pale on Dark, with its hue, and turns greys', () => {
  const pale = themed('dark', [0.8, 0.9, 1])
  expect(light(pale)).toBeGreaterThan(0.5)
  expect(pale[2]).toBeGreaterThan(pale[0])
  expect(light(themed('dark', [0.9, 0.9, 0.9]))).toBeLessThan(0.4)
})
it('blends coloured edges towards dark paper without darkening a solid pale fill', () => {
  const white = [255, 255, 255]
  const red = [204, 39, 39]
  const pink = [242, 201, 201]
  const pixels = Uint8ClampedArray.from([white, pink, red, [230, 147, 147], white, pink, pink, pink].flatMap((rgb) => [...rgb, 255]))
  const vertical = pixels.slice()
  recolour('dark', vertical, 1)
  recolour('dark', pixels)
  expect(vertical).toEqual(pixels)
  const at = (n: number) => [...pixels.slice(n * 4, n * 4 + 3)]
  const blend = (coverage: number) => at(0).map((paper, i) => paper + coverage * (at(2)[i]! - paper))
  near(at(1), blend(0.25), 2)
  near(at(3), blend(0.5), 2)
  near(at(6), themed('dark', [242 / 255, 201 / 255, 201 / 255]).map((v) => v * 255), 5)
})

it('does not borrow ink across a row boundary or from another colour', () => {
  const paper = [255, 255, 255]
  const pink = [242, 201, 201]
  const red = [204, 39, 39]
  const blue = [39, 39, 204]
  const pixels = Uint8ClampedArray.from([paper, paper, red, pink, blue, paper].flatMap((rgb) => [...rgb, 255]))
  recolour('dark', pixels, 3)
  near([...pixels.slice(12, 15)], themed('dark', [242 / 255, 201 / 255, 201 / 255]).map((v) => v * 255), 5)
})

it('is the same without a graphics card, to a step that no eye sees', () => {
  const colours = [[255, 255, 255], [0, 0, 0], [52, 52, 52], [200, 230, 255], [217, 26, 26]]
  const pixels = Uint8ClampedArray.from(colours.flatMap((rgb) => [...rgb, 255]))
  recolour('dark', pixels)
  colours.forEach((rgb, n) => near([...pixels.slice(n * 4, n * 4 + 3)].map((v) => v / 255), themed('dark', rgb.map((v) => v / 255) as never), 5 / 255))
})
