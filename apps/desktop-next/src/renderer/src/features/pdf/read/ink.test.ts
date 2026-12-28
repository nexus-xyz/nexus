import { expect, it } from 'vitest'
import type { Pair } from '@shared/pdfNotes'
import { Stroke, touches } from './ink'

// The rules are of nexus #2834.

it('calms a hand that shakes, and ends where the pen was lifted', () => {
  const stroke = new Stroke()
  for (let n = 0; n <= 60; n++) stroke.to([n / 4, n % 2], n / 120, 0.1)
  const points = stroke.end([15, 0])
  const middle = points.slice(5, -1).map(([, y]) => y)
  expect(Math.max(...middle) - Math.min(...middle)).toBeLessThan(0.5)
  expect(points.at(-1)).toEqual([15, 0])
})
it('makes a dot of a press', () => {
  const stroke = new Stroke()
  stroke.to([3, 4], 0, 0.5)
  expect(stroke.end([3, 4])).toEqual([[3, 4], [3.015625, 4]])
})
it('rubs out what it passes, between two of its own places too', () => {
  const line: Pair[] = [[0, 0], [100, 0]]
  expect([touches(line, [50, -40], [50, 40], 1), touches(line, [50, 5], [60, 5], 6), touches(line, [50, 9], [60, 9], 6), touches([[5, 5], [5.02, 5]], [5, 5], [5, 5], 1)]).toEqual([true, true, false, true])
})
