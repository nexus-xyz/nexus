import { expect, it } from 'vitest'
import { difference, pathData, textRuns } from './vectorData'

it('keeps font remapping and applies PDF spacing before the next run', () => {
  const glyph = { fontChar: '\ue123', width: 500 }
  const result = textRuns([glyph, glyph, 100, { ...glyph, isSpace: true }, glyph],
    { size: 10, unit: 0.001, char: 0, word: 2, horizontal: 0.5 })
  expect(result).toEqual({
    runs: [{ x: 0, text: '\ue123\ue123' }, { x: 4.5, text: '\ue123' }, { x: 8, text: '\ue123' }],
    advance: 10.5,
  })
})

it('decodes packed curves and closes the SVG path', () => {
  expect(pathData(new Float32Array([0, 1, 2, 1, 3, 4, 2, 0, 1, 2, 3, 4, 5, 3, 6, 7, 8, 9, 4])))
    .toBe('M1 2L3 4C0 1 2 3 4 5Q6 7 8 9Z')
})

it('rejects truncated path coordinates', () => {
  expect(() => pathData(new Float32Array([0, 2]))).toThrow('Invalid PDF path')
})

it('counts a pixel once only when a channel exceeds the threshold', () => {
  const a = new Uint8ClampedArray([32, 0, 0, 255, 0, 1, 60, 255])
  const b = new Uint8ClampedArray([0, 0, 0, 255, 33, 41, 0, 255])
  expect(difference(a, b)).toEqual({ meanAbsoluteRGBA: [32.5, 20, 30, 0], fractionOverThreshold: 0.5 })
})
