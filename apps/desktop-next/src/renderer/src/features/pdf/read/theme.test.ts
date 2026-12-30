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
it('puts a whole page on the paper as it puts one colour', () => {
  const some = (n: number) => Math.imul(n + 1, 0x9e3779b1) >>> 0
  const colours = [0xffffff, 0, 0x343434, 0xc8e6ff, 0xd91a1a, ...Array.from({ length: 5000 }, (_, n) => some(n) >>> 8)]
  const page = [...colours, ...colours].map((hex) => [hex >> 16, (hex >> 8) & 255, hex & 255])
  for (const theme of ['sepia', 'dark'] as const) {
    const pixels = Uint8ClampedArray.from(page.flatMap((rgb) => [...rgb, 255]))
    recolour(theme, pixels)
    page.forEach((rgb, n) => near([...pixels.slice(n * 4, n * 4 + 3)], themed(theme, rgb.map((v) => v / 255) as never).map((v) => v * 255), 0.51))
  }
})
