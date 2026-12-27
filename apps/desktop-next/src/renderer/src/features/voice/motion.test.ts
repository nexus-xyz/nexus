import { expect, test } from 'vitest'
import { FRAME, follow, LAYERS, layerOpacity, layerScale, MarkMotion, ringTicks, TICKS } from './motion'

const at = (more = {}) => ({ level: 1, since: 0, clock: 0, still: false, ...more })

test('the level rises in 40 ms and falls in 180, and with less motion it takes a second', () => {
  expect(follow(0, 1, 40, false)).toBeCloseTo(1 - Math.exp(-1))
  expect(follow(1, 0, 180, false)).toBeCloseTo(Math.exp(-1))
  expect(follow(0, 1, 40, true)).toBeLessThan(0.05)
})

test('the light reaches the eye first; the rim moves at most 1 % and the eye 4, and nothing with less motion', () => {
  expect(layerOpacity('listening', LAYERS - 1, at({ level: 0.2 }))).toBeGreaterThan(layerOpacity('listening', 0, at({ level: 0.2 })))
  for (const clock of [0, 120, 333, 900])
    for (const state of ['speaking', 'listening'] as const) {
      expect(Math.abs(1 - layerScale(state, 0, at({ clock })))).toBeLessThanOrEqual(0.01)
      expect(Math.abs(1 - layerScale(state, LAYERS - 1, at({ clock })))).toBeLessThanOrEqual(0.04)
      expect(layerScale(state, 5, at({ clock, still: true }))).toBe(1)
    }
})

test('the ring has 64 ticks of 3 to 12, all alike while it thinks, and short with less motion', () => {
  const ticks = ringTicks('speaking', at({ level: 0.5, clock: 100 }))
  expect(ticks).toHaveLength(TICKS)
  for (const length of ticks) expect(length >= 3 && length <= 12).toBe(true)
  expect(new Set(ringTicks('thinking', at({ clock: 1200 })).map((length) => length.toFixed(3)))).toEqual(new Set(['6.000']))
  expect(new Set(ringTicks('speaking', at({ still: true })))).toEqual(new Set([3]))
})

test('a change of state fades across, and a mark at rest stops drawing where it looks as drawn', () => {
  const mark = new MarkMotion()
  const run = (ms: number, still = false) => {
    let frame = mark.tick(FRAME, 0, still)
    for (let past = FRAME; past < ms; past += FRAME) frame = mark.tick(FRAME, 0, still)
    return frame
  }
  mark.set('thinking')
  run(1_000)
  mark.set('muted')
  const first = mark.tick(FRAME, 0, false)
  expect(first.mark).toBeGreaterThan(0.9)
  expect(first.moves).toBe(true)
  const last = run(2_000)
  expect(last).toMatchObject({ mark: 0.4, moves: false })
  expect(last.angle % 60).toBe(0)
})
