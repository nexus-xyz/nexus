import { describe, expect, it } from 'vitest'
import { breath, dotLight, LOOP, markLayers, pickSolid, project, segments, SOLIDS } from './geometry'

describe('the live marks', () => {
  it('reads the mark as eleven closed layers, rim first, inside a unit radius', () => {
    const layers = markLayers()
    expect(layers).toHaveLength(11)
    const reach = (points: readonly (readonly [number, number])[]) => Math.max(...points.map(([x, y]) => Math.hypot(x, y)))
    expect(reach(layers[0]![1])).toBeGreaterThan(0.9)
    expect(reach(layers[0]![1])).toBeLessThanOrEqual(1)
    expect(reach(layers[10]![1])).toBeLessThan(reach(layers[0]![1]) / 2)
  })

  it('picks one of the three icons for a turn, keeps it, and spreads them evenly', () => {
    const counts = { depth: 0, globe: 0, gyro: 0 }
    for (let turn = 0; turn < 3000; turn++) counts[pickSolid(`session turn-${turn}`)]++
    for (const count of Object.values(counts)) {
      expect(count).toBeGreaterThan(850)
      expect(count).toBeLessThan(1150)
    }
    expect(pickSolid('a b')).toBe(pickSolid('a b'))
  })

  it('keeps every icon in its box and its lights between 0 and 1', () => {
    for (const solid of SOLIDS)
      for (const t of [0, 1.7, 13.3, 84, 167.9]) {
        const parts = segments(solid, t, false)
        expect(parts.length).toBeGreaterThan(0)
        for (const { from, to, light } of parts) {
          expect(light).toBeGreaterThanOrEqual(0)
          expect(light).toBeLessThanOrEqual(1)
          for (const end of [from, to]) {
            const [x, y] = project(end, 120)
            for (const value of [x, y]) {
              expect(value).toBeGreaterThanOrEqual(-2)
              expect(value).toBeLessThanOrEqual(122)
            }
          }
        }
      }
  })

  it('loops each motion without a jump, and stands still facing front', () => {
    for (const solid of SOLIDS) {
      const [start, end] = [segments(solid, 0, false), segments(solid, LOOP, false)]
      start.forEach((a, at) => a.from.forEach((value, axis) => expect(Math.abs(value - end[at]!.from[axis]!)).toBeLessThan(1e-2)))
    }
    expect(segments('depth', 0, true)).toEqual(segments('depth', 50, true))
  })

  it('breathes each layer down to 35 % and back, from the crossing out to the rim', () => {
    expect(breath(10, 0, 60)).toBeCloseTo(1)
    expect(breath(10, 1.2, 60)).toBeCloseTo(0.35)
    expect(breath(10, 2.4, 60)).toBeCloseTo(1)
    // At the core's darkest, the rim, 700 ms behind, is still brighter. Under 24 px the layers breathe as one.
    expect(breath(0, 1.2, 60)).toBeGreaterThan(breath(10, 1.2, 60) + 0.1)
    expect(breath(0, 1.2, 16)).toBeCloseTo(breath(10, 1.2, 16))
  })

  it('carries the dots left to right, and leaves the strip dark between passes', () => {
    const lit = (phase: number) => Array.from({ length: 60 }, (_, i) => i).filter((i) => [0, 1].some((j) => dotLight(i, j, 60, phase) > 0))
    expect(lit(0).every((i) => i < 30)).toBe(true)
    expect(lit(0.5).some((i) => i >= 25 && i < 35)).toBe(true)
    expect(lit(0.85).every((i) => i > 20)).toBe(true)
    for (let i = 0; i < 60; i++) expect(Math.abs(dotLight(i, 0, 60, 0) - dotLight(i, 0, 60, 1))).toBeLessThan(0.05)
  })
})
