import { bundledLanguages } from 'shiki/langs'
import { expect, it } from 'vitest'
import { LANGUAGES } from './languages'

it('names what the worker can colour', () => {
  expect(LANGUAGES).toEqual(Object.keys(bundledLanguages))
})
