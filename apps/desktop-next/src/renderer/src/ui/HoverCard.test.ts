import { expect, it } from 'vitest'
import { isWarm } from './HoverCard'

it('opens the next card at once while one is open, or for a moment after it closed', () => {
  expect(isWarm(1000, true, 0)).toBe(true)
  expect(isWarm(1000, false, 800)).toBe(true)
  expect(isWarm(1000, false, 700)).toBe(false)
  // A press clears the moment: the next card waits again.
  expect(isWarm(1000, false, 0)).toBe(false)
})
