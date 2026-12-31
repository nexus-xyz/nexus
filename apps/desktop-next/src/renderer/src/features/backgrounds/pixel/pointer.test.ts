import { describe, expect, it } from 'vitest'
import { lean, MARKS, Trail } from './pointer'

describe('the grass at a mark of the pointer', () => {
  it('leans in with the stroke, then swings back past upright and settles', () => {
    expect(lean(1, 0)).toBe(0)
    expect(lean(1, 0.2)).toBeGreaterThan(0)
    expect(lean(1, 0.2)).toBeLessThan(lean(1, 0.4))
    // cos(2.6 t) turns at about 0.6 s: then it leans the other way.
    expect(lean(1, 0.8)).toBeLessThan(0)
    expect(Math.abs(lean(1, 3))).toBeLessThan(Math.abs(lean(1, 0.4)))
    expect(lean(1, 6.5)).toBe(0)
  })
  it('leans the way the pointer went, as far as it was pushed', () => {
    expect(lean(-1, 0.3)).toBeCloseTo(-lean(1, 0.3))
    expect(lean(0.5, 0.3)).toBeCloseTo(lean(1, 0.3) / 2)
  })
  it('is upright once the swing is too small to see', () => {
    // A light push dies away below a hundredth long before six seconds.
    expect(lean(0.05, 2)).toBe(0)
    expect(lean(1, 0.4)).toBeCloseTo(Math.exp(-0.4 / 1.4) * Math.cos(1.04))
  })
})

describe("the pointer's path", () => {
  it('marks every twelve canvas pixels, with its sideways speed', () => {
    const trail = new Trail()
    trail.move(100, 100, 0, 1000)
    trail.move(105, 100, 10, 1000)
    expect(trail.pack(20).every((value) => value === 0)).toBe(true)
    trail.move(120, 100, 20, 1000)
    const [x, y, z] = trail.pack(220)
    expect([x, y]).toEqual([120, 100])
    // 20 px of a 1000 px canvas in 20 ms is one width a second: tanh(1.6) of push.
    expect(z).toBeCloseTo(lean(Math.tanh(1.6), 0.2), 5)
    trail.move(100, 100, 40, 1000)
    expect(trail.pack(240)[6]).toBeLessThan(0)
  })
  it('keeps the last twenty marks, and starts again where the pointer comes back', () => {
    const trail = new Trail()
    for (let at = 0; at <= 30; at++) trail.move(at * 20, 0, at * 16, 1000)
    const packed = trail.pack(30 * 16 + 200)
    expect(packed).toHaveLength(MARKS * 4)
    expect(packed[0]).toBe(11 * 20)
    trail.leave()
    trail.move(0, 0, 1000, 1000)
    trail.move(20, 0, 1016, 1000)
    expect(trail.pack(1200)[MARKS * 4 - 4]).toBe(20)
  })
  it('forgets everything when the scene stands still', () => {
    const trail = new Trail()
    trail.move(0, 0, 0, 100)
    trail.move(50, 0, 16, 100)
    trail.clear()
    expect(trail.pack(200).every((value) => value === 0)).toBe(true)
  })
})
