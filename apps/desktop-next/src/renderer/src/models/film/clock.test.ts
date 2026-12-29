import { expect, test } from 'vitest'
import { Clock } from './clock'

const revision = 'abcde123'
const start = { kind: 'clock', revision, frame: 25, rate: 1, playing: true, waiting: false, seq: 0, sent: 1000 }

test('counts from send time, changes speed, holds when waiting, then stops on the actual pause frame', () => {
  const clock = new Clock(revision, 300, 30)
  clock.read(start, 1100)
  expect(clock.frame(1500)).toBe(40)
  expect(clock.confirmed).toBeUndefined()
  clock.read({ ...start, frame: 40, rate: 2, sent: 1500 }, 1510)
  expect(clock.frame(2000)).toBe(70)
  clock.read({ ...start, waiting: true, frame: 70, sent: 2000 }, 2010)
  expect(clock.frame(4500)).toBe(70)
  clock.read({ ...start, frame: 70, sent: 4500 }, 4500)
  expect(clock.frame(5000)).toBe(85)
  clock.read({ ...start, frame: 84, playing: false, sent: 5000 }, 5010)
  expect(clock.frame(8000)).toBe(84)
  expect(clock.confirmed).toBe(84)
})

test('only the latest seek can settle, including rapid steps on a reconnected page', () => {
  const clock = new Clock(revision, 300, 30)
  clock.read({ ...start, seq: 53, playing: false }, 1000)
  const first = clock.seek(200)
  const last = clock.step(-10, 1000)
  expect(last).toEqual({ kind: 'seek', frame: 190, seq: 55 })
  clock.read({ ...start, ...first, kind: 'clock', playing: false }, 1001)
  expect(clock.confirmed).toBeUndefined()
  expect(clock.frame(1001)).toBe(25)
  clock.read({ ...start, ...last, kind: 'clock', playing: false }, 1002)
  expect(clock.confirmed).toBe(190)
  expect(clock.seek(-10).frame).toBe(0)
  expect(clock.seek(300).frame).toBe(299)
})

test('wraps a half-open range and holds at the last frame without a loop', () => {
  const clock = new Clock(revision, 72, 30)
  clock.read(start, 1000)
  clock.loop = { from: 10, to: 40 }
  expect(clock.frame(1500)).toBe(10)
  expect(clock.frame(3700)).toBe(16)
  clock.loop = null
  expect(clock.frame(3700)).toBe(71)
})

test('a shorter cut clamps the place, clears an invalid loop and waits for its own clock', () => {
  const clock = new Clock(revision, 300, 30)
  clock.read(start, 1000)
  clock.loop = { from: 20, to: 200 }
  clock.seek(111)
  clock.change('dddddddd', 9, 24, 1500)
  expect(clock.frame(1500)).toBe(8)
  expect(clock.loop).toBeNull()
  expect(clock.read(start, 1500)).toBeUndefined()
  clock.read({ ...start, revision: 'dddddddd', frame: 1, sent: 1500 }, 1500)
  expect(clock.frame(1750)).toBe(7)
})

test('wrong, malformed, late and out-of-film messages have no effect', () => {
  const clock = new Clock(revision, 30, 30)
  clock.read({ ...start, playing: false }, 1000)
  for (const change of [{ frame: 30 }, { frame: NaN }, { rate: Infinity }, { sent: 900 }, { sent: 9000 }, { seq: 9 }, { revision: 'deadbeef' }]) {
    expect(clock.read({ ...start, ...change }, 1001)).toBeUndefined()
  }
  for (const bad of [null, 'play', [], { kind: 'key', key: {} }]) expect(clock.read(bad, 1001)).toBeUndefined()
  expect(clock.confirmed).toBe(25)
  const picked = { kind: 'picked', revision, frame: 25, area: { x: 0.2, y: 0, width: 0.8, height: 1 }, element: null }
  expect(clock.read({ ...picked, frame: 23 }, 1002)).toBeUndefined()
  expect(clock.read({ ...picked, area: { ...picked.area, x: 0.7 } }, 1002)).toBeUndefined()
  expect(clock.read(picked, 1002)).toEqual(picked)
})
