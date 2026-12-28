import { expect, test } from 'vitest'
import { slower, tooBusy } from './baseline'

const base = { at: '', computer: '', values: { key: 20, start: 1800 } }
const key = (value: number) => ({ name: 'key', value, noise: 20, unit: 'ms' })

test('a number fails only past half as much again and past its noise', () => {
  expect(slower(base, [key(38), { name: 'start', value: 2600, noise: 400, unit: 'ms' }])).toEqual([])
  expect(slower(base, [key(41), { name: 'start', value: 2800, noise: 400, unit: 'ms' }])).toEqual(['key: 41 ms, and it was 20 ms', 'start: 2800 ms, and it was 1800 ms'])
})

test('a number the saved run did not have is not judged', () => {
  expect(slower(base, [{ name: 'new', value: 900, noise: 1, unit: 'ms' }])).toEqual([])
})

test('a busy computer is not judged', () => {
  expect(tooBusy(3.9, 8)).toBeUndefined()
  expect(tooBusy(12, 8)).toMatch(/12\.0 on 8 cores/)
})
