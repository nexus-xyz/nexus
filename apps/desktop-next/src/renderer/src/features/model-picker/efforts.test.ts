import { expect, it } from 'vitest'
import { effortsOf, effortWord } from './efforts'

const levels = [{ value: 'low', name: 'Low' }, { value: 'xhigh', name: 'XHigh' }]

it('offers the model’s own level first, and says each as people do', () => {
  expect(effortsOf(levels, null).map(({ label }) => label)).toEqual(['Default', 'Low', 'Extra high'])
})
it('keeps a level that is set though the model offers it no more, and offers nothing where there is none', () => {
  expect(effortsOf([], 'max').map(({ value }) => value)).toEqual(['', 'max'])
  expect(effortsOf([], null)).toEqual([])
})
it('says the level on the button, also when nobody picked one', () => {
  expect(effortWord(levels, 'xhigh')).toBe('Extra high')
  expect(effortWord(levels, null)).toBe('Default')
  // The lists come later than the session does.
  expect(effortWord(undefined, 'high')).toBe('High')
  expect(effortWord([], null)).toBeUndefined()
})
