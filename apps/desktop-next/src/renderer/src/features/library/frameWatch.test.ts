import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import { BEGUN, SILENT, SLOW, watchFrame } from './frameWatch'

const LOADED = { nexusFrame: 1, type: 'loaded' }
beforeEach(() => void vi.useFakeTimers())
afterEach(() => void vi.useRealTimers())
const start = () => {
  const told: string[] = []
  return { told, watch: watchFrame({ here: () => told.push('here'), lost: (why) => told.push(why) }) }
}

test('a page that says it is there shows once it has loaded', () => {
  const { told, watch } = start()
  expect(watch.heard(LOADED)).toBe(true)
  expect(told).toEqual([])
  watch.loaded()
  vi.advanceTimersByTime(SLOW * 2)
  expect(told).toEqual(['here'])
})
test('its word may come after the load', () => {
  const { told, watch } = start()
  watch.loaded()
  vi.advanceTimersByTime(SILENT - 1)
  watch.heard(LOADED)
  vi.advanceTimersByTime(SLOW)
  expect(told).toEqual(['here'])
})
test('a page with something slow in it shows meanwhile', () => {
  const { told, watch } = start()
  watch.heard(LOADED)
  vi.advanceTimersByTime(BEGUN)
  expect(told).toEqual(['here'])
})
test('a frame that loads and says nothing was refused', () => {
  const { told, watch } = start()
  watch.loaded()
  vi.advanceTimersByTime(SILENT)
  expect(told).toEqual(['refused'])
})
test('a notice is no page', () => {
  const { told, watch } = start()
  watch.heard({ nexusFrame: 1, type: 'notice', status: 403 })
  watch.loaded()
  vi.advanceTimersByTime(SLOW)
  expect(told).toEqual(['refused'])
})
test('a slow one is said to be slow, and still shows when it comes', () => {
  const { told, watch } = start()
  vi.advanceTimersByTime(SLOW)
  expect(told).toEqual(['slow'])
  watch.heard(LOADED)
  watch.loaded()
  expect(told).toEqual(['slow', 'here'])
})
test('a page that is here cannot take itself away, and other words are not for the watch', () => {
  const { told, watch } = start()
  watch.heard(LOADED)
  watch.loaded()
  expect(watch.heard({ nexusFrame: 1, type: 'notice', status: 500 })).toBe(true)
  // A link in it that opens in the frame.
  watch.loaded()
  vi.advanceTimersByTime(SLOW)
  expect(told).toEqual(['here'])
  for (const other of [null, 'loaded', { nexusDesign: 1, type: 'ready' }, { type: 'loaded' }]) expect(watch.heard(other)).toBe(false)
})
test('nothing comes after the end', () => {
  const { told, watch } = start()
  watch.end()
  vi.advanceTimersByTime(SLOW)
  expect(told).toEqual([])
})
