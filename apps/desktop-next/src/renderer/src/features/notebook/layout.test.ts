import { expect, it } from 'vitest'
import { keepRows, openAt, rowsLeft } from './layout'

const cells = [{ key: 'a' }, { key: 'b' }, { key: 'c' }]

it('opens at the place that was left, from the heights measured before and an estimate for the others', () => {
  const measured = [{ key: 'b', size: 500 }, { key: 'c', size: 2000 }, { key: 'gone', size: 900 }]
  expect(openAt(cells, measured, 2, 1500, 100)).toBe(2100)
})

it('opens at the start of a cell that was not measured, however far into it the place is', () => {
  expect(openAt(cells, [], 2, 1500, 100)).toBe(200)
  expect(openAt(cells, [{ key: 'b', size: 500 }], 2, 1500, 100)).toBe(600)
})

it('keeps the rows of a few notebooks only, and not for another version or width', () => {
  for (let n = 0; n < 9; n++) keepRows('book-' + n, { version: 'v1', width: 400, rows: [] })
  expect(rowsLeft('book-0', 'v1', 400)).toBeUndefined()
  expect(rowsLeft('book-8', 'v1', 400)).toEqual([])
  expect(rowsLeft('book-8', 'v2', 400)).toBeUndefined()
  expect(rowsLeft('book-8', 'v1', 390)).toBeUndefined()
  keepRows('book-8', undefined)
  expect(rowsLeft('book-8', 'v1', 400)).toBeUndefined()
})
