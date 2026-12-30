import { expect, it } from 'vitest'
import { startOf } from './layout'

it('finds where a row starts from the heights measured before, and estimates the others', () => {
  const cells = [{ key: 'a' }, { key: 'b' }, { key: 'c' }]
  const measured = [{ key: 'b', size: 500 }, { key: 'gone', size: 900 }]
  expect(startOf(cells, measured, 2, 100)).toBe(600)
  expect(startOf(cells, [], 2, 100)).toBe(200)
})
