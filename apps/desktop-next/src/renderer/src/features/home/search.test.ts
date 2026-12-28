import { expect, it } from 'vitest'
import { matching } from './search'

const names = ['my-website', 'website', 'api', 'feature/login web']
it('matches every word, and puts what starts with it first', () => {
  expect(matching(names, '', String)).toEqual(names)
  expect(matching(names, 'WEB', String)).toEqual(['website', 'my-website', 'feature/login web'])
  expect(matching(names, 'web login', String)).toEqual(['feature/login web'])
  expect(matching(names, 'nope', String)).toEqual([])
})
