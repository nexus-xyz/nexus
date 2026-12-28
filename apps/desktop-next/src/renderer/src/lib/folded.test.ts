import { expect, it } from 'vitest'
import { folded } from './folded'

it('folds facts in the words of their columns', () => {
  expect(folded([['Succeeded', '3'], ['Failed', '1']])).toBe('Succeeded 3 · Failed 1')
  expect(folded([['Context', '200k']])).toBe('Context 200k')
})
