import { expect, test, vi } from 'vitest'
import { scrolled } from './rush'

vi.useFakeTimers()

test('a fast scroll is a rush only on a computer that comes late', () => {
  let [at, top] = [1_000, 0]
  const go = (ms: number, px: number) => scrolled((top += px), (at += ms))
  // 11 px a ms, and each frame in time.
  for (let n = 0; n < 20; n++) expect(go(16, 180)).toBe(false)
  // One late frame: from here on it is.
  expect(go(80, 900)).toBe(true)
  expect(go(16, 180)).toBe(true)
  // Slow enough to see something.
  expect(go(40, 40)).toBe(false)
  // It keeps up again for a while.
  for (let n = 0; n < 45; n++) go(16, 10)
  expect(go(16, 180)).toBe(false)
  // The first move after a stop.
  expect(go(5_000, 900)).toBe(false)
})
