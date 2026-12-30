import { expect, it } from 'vitest'
import { keepRows, rowsLeft, startOf } from './layout'

it('finds where a row starts from the heights measured before, and estimates the others', () => {
  const cells = [{ key: 'a' }, { key: 'b' }, { key: 'c' }]
  const measured = [{ key: 'b', size: 500 }, { key: 'gone', size: 900 }]
  expect(startOf(cells, measured, 2, 100)).toBe(600)
  expect(startOf(cells, [], 2, 100)).toBe(200)
})

it('keeps the rows of a few notebooks only, and not for a file that has changed since', () => {
  for (let n = 0; n < 9; n++) keepRows('book-' + n, { version: 'v1', width: 400, rows: [] })
  expect(rowsLeft('book-0', 'v1')).toBeUndefined()
  expect(rowsLeft('book-8', 'v1')).toMatchObject({ width: 400 })
  expect(rowsLeft('book-8', 'v2')).toBeUndefined()
  keepRows('book-8', undefined)
  expect(rowsLeft('book-8', 'v1')).toBeUndefined()
})
