import { expect, it } from 'vitest'
import { hours, percent, spell } from './usageWords'

it('says a little and nearly all as they are', () => {
  expect([0, 0.004, 0.873, 0.996, 1].map(percent)).toEqual(['0%', '<1%', '87%', '>99%', '100%'])
  expect([0, 0.02, 12.34].map(hours)).toEqual(['0 h', '<0.1 h', '12.3 h'])
})
it('says that a length is about right', () => {
  expect([400, 9_000, 59_700, 720_000, 5_400_000].map(spell)).toEqual(['<1 s', '~9 s', '~1 min', '~12 min', '~1.5 h'])
})
