import { expect, test } from 'vitest'
import { between, drawer, gridOf, PLACES } from './places'

const grid = gridOf(400, 250, 1)
const picture = (...args: Parameters<ReturnType<typeof drawer>>) => [...drawer(grid)(...args)]
const ink = (levels: number[]) => levels.reduce((sum, one) => sum + one, 0) / levels.length

test('each step sees the same place from elsewhere', () => {
  const views = PLACES.map((at) => picture(at))
  expect(new Set(views.map(String)).size).toBe(PLACES.length)
  // None is empty, and none so full that the card is lost on it.
  for (const view of views) expect(ink(view)).toBeGreaterThan(8)
  for (const view of views) expect(ink(view)).toBeLessThan(110)
})
test('the way between two places begins at one and ends at the other', () => {
  const [a, b] = [PLACES[0]!, PLACES[1]!]
  expect(between(a, b, 0)).toEqual(a)
  for (const [key, value] of Object.entries(between(a, b, 1))) expect(value).toBeCloseTo(b[key as keyof typeof b])
})
test('a wave lights the place up, and is gone at its end', () => {
  const at = PLACES[1]!
  const [still, on, over] = [picture(at), picture(at, { share: 0.3, x: 0, y: -0.2 }), picture(at, { share: 1, x: 0, y: -0.2 })]
  expect(ink(on)).toBeGreaterThan(ink(still) * 1.1)
  expect(over).toEqual(still)
})
