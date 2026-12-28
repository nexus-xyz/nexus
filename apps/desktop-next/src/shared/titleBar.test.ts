import { expect, test } from 'vitest'
import { lightsAt, lightsRoom } from './titleBar'

test('the first button clears the traffic lights at every zoom, and both are in the middle of the bar', () => {
  for (const zoom of [0.5, 0.8, 1, 1.5, 2]) {
    // The page's 12 px and the room, as the window counts them.
    expect((12 + lightsRoom(zoom)) * zoom).toBeCloseTo(78)
    const { y } = lightsAt(zoom)
    expect(y).toBeGreaterThanOrEqual(0)
    expect(Math.abs(y + 7 - 18 * zoom)).toBeLessThanOrEqual(0.5)
  }
})
