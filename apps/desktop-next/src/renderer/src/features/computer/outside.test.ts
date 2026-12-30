import { expect, test } from 'vitest'
import { outsideAccessOf } from './outside'

test('the engine that keeps the switch lets the person change it, and says what it keeps', () => {
  expect(outsideAccessOf(true, { outsideAccess: true }, { outsideAccess: false })).toEqual({ on: true, canChange: true })
  expect(outsideAccessOf(true, { outsideAccess: false }, { outsideAccess: true })).toEqual({ on: false, canChange: true })
})

test('an engine that does not keep it, or has not answered, only shows the file', () => {
  // An older engine says nothing of it: it would not apply a change.
  expect(outsideAccessOf(true, {}, { outsideAccess: true })).toEqual({ on: true, canChange: false })
  expect(outsideAccessOf(false, { outsideAccess: true }, { outsideAccess: false })).toEqual({ on: false, canChange: false })
  expect(outsideAccessOf(undefined, undefined, undefined)).toEqual({ on: undefined, canChange: false })
})
