import { expect, it } from 'vitest'
import { BARS, DOT, look, Wave } from './wave'

const row = (wave: Wave, now: number) => Array.from({ length: BARS }, (_, bar) => wave.at(bar, now))

it('shows the voice coming in on the right and moving to the left', () => {
  const wave = new Wave()
  wave.push([0, 0, 0, 0], 0)
  wave.push([1, 1, 1, 1], 100)
  expect(row(wave, 100).every((level) => level === 0)).toBe(true)
  const after = row(wave, 200)
  expect(after.at(-1)).toBe(1)
  expect(after[0]).toBe(0)
  wave.push([0, 0, 0, 0], 200)
  const later = row(wave, 300)
  expect(later.at(-1)).toBe(0)
  expect(later.at(-3)).toBe(1)
})

it('waits where it is when the sound comes late, and is flat after a new start', () => {
  const wave = new Wave()
  wave.push([0.2, 0.4, 0.6, 0.8], 0)
  expect(row(wave, 5000)).toEqual(row(wave, 100))
  wave.clear()
  expect(row(wave, 5000)).toEqual(Array(BARS).fill(0))
})

it('stays gray and flat until the person can speak, whatever the microphone hears', () => {
  const before = look(BARS - 1, 1, 0, undefined, false)
  const after = look(BARS - 1, 0, 0, 500, false)
  expect(before.height).toBe(DOT)
  expect(after.height).toBe(DOT)
  expect(before.solid).toBeLessThan(0.35)
  expect(after.solid).toBeGreaterThan(0.85)
  expect(look(BARS - 1, 0.5, 0, 500, false).height).toBeGreaterThan(12)
  // With less motion it is solid at once.
  expect(look(BARS - 1, 0, 0, 0, true).solid).toBeGreaterThan(0.85)
})
