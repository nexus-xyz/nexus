import { expect, test } from 'vitest'
import { isNew } from './onWeb'

test('only somebody who met Nexus on no device, and has no session, is new', () => {
  expect(isNew({ firstOpen: true, sessions: 0 })).toBe(true)
  expect(isNew({ firstOpen: false, sessions: 0 })).toBe(false)
  expect(isNew({ firstOpen: true, sessions: 1 })).toBe(false)
})
