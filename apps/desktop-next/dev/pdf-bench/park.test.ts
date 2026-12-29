import { expect, it } from 'vitest'
import { targetSpot, changedFraction, delta, footprint, passes } from './parkData'

it('counts both renderers and the GPU separately from the whole app', () => {
  const samples = [
    { pid: 1, type: 'Browser', mb: 50 },
    { pid: 2, type: 'Tab', mb: 30 },
    { pid: 3, type: 'GPU', mb: 20 },
    { pid: 4, type: 'Tab', mb: 40 },
  ]
  const blank = footprint(samples.slice(0, 3))
  const live = footprint(samples)
  expect(live.allMB).toBe(140)
  expect(live.readerMB).toBe(90)
  expect(delta(blank.readerMB, live.readerMB)).toBe(40)
})

it('keeps missing process measurements out of the decision', () => {
  const samples = [{ pid: 2, type: 'Tab', mb: 30 }]
  expect(footprint(samples).readerMB).toBeNull()
  const partial = footprint([...samples, { pid: 3, type: 'GPU', mb: null }])
  expect(delta(40, partial.readerMB)).toBeNull()
  expect(passes(null, 10, 0, true)).toBe(false)
})

it('counts changed pixels once and rejects empty or mismatched captures', () => {
  const pane = new Uint8Array(8)
  expect(changedFraction(pane, Uint8Array.of(1, 2, 3, 4, 0, 0, 0, 0))).toBe(0.5)
  expect(() => changedFraction(pane, pane.slice(4))).toThrow()
  expect(() => changedFraction(new Uint8Array(), new Uint8Array())).toThrow()
})

it('requires host exit and all three parking targets', () => {
  expect(passes(15, 150, 0.0099, true)).toBe(true)
  expect(passes(15.1, 150, 0, true)).toBe(false)
  expect(passes(15, 151, 0, true)).toBe(false)
  expect(passes(15, 150, 0.01, true)).toBe(false)
  expect(passes(15, 150, 0, false)).toBe(false)
})

it('preserves the offset on page 30 and rejects a different page', () => {
  expect(targetSpot({ page: 30, down: 0.25 })).toEqual({ page: 30, down: 0.25 })
  expect(() => targetSpot({ page: 1, down: 0 })).toThrow()
  expect(() => targetSpot({ page: 30, down: NaN })).toThrow()
})
