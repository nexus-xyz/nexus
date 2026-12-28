import { describe, expect, it } from 'vitest'
import { cut, LOOKS, lookOf, nextUnused, strokes, type Stroke, VIEW } from './facet'

const SIZES = [16, 24, 48, 96]
const reach = ({ points }: Stroke) => Math.max(...points.map(([x, y]) => Math.hypot(x, y)))

describe('a bot’s mark', () => {
  it('has fewer layers when it is small, and no line under its thinnest', () => {
    for (const look of LOOKS)
      for (const size of SIZES) {
        const lines = strokes(look, size)
        const [layers, thinnest] = cut(size)
        expect(lines).toHaveLength(layers)
        for (const line of lines) expect(line.width).toBeGreaterThanOrEqual((thinnest * 2 * VIEW) / size - 1e-9)
      }
    expect(SIZES.map((size) => cut(size)[0])).toEqual([3, 4, 6, 11])
  })

  it('nests each layer in the last, down to the same opening at every size', () => {
    for (const look of LOOKS) {
      const cores = SIZES.map((size) => {
        const reaches = strokes(look, size).map(reach)
        expect(reaches).toEqual([...reaches].sort((a, b) => b - a))
        return reaches.at(-1)!
      })
      expect(Math.max(...cores) - Math.min(...cores)).toBeLessThan(0.5)
    }
  })

  it('is heaviest a third of the way in', () => {
    const widths = strokes('diamond', 96).map(({ width }) => width)
    expect([2, 3, 4]).toContain(widths.indexOf(Math.max(...widths)))
  })

  it('keeps the look that was saved, and gives one without the same one each time', () => {
    expect(lookOf({ avatar: ' Iris ', id: 'bot_1' })).toBe('orbit')
    expect(lookOf({ avatar: 'smiley', id: 'bot_42' })).toBe(lookOf({ avatar: '', id: 'bot_42' }))
    expect(new Set(Array.from({ length: 60 }, (_, i) => lookOf({ avatar: '', id: `bot_${i}` }))).size).toBe(LOOKS.length)
  })

  it('gives a new bot a look that no other has, then the least used', () => {
    expect(nextUnused([])).toBe('triangle')
    expect(nextUnused(['triangle', 'pentagon'])).toBe('diamond')
    expect(nextUnused([...LOOKS, 'triangle'])).toBe('diamond')
  })
})
