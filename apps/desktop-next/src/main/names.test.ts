import { expect, it } from 'vitest'
import { namesOf } from './names'

it('gives no two kinds of build one item in the Keychain, and one of an older Nexus app to none', () => {
  const keys = [true, false].flatMap((signed) => [true, false].map((replaces) => namesOf({ signed, replaces }).key))
  expect(new Set([...keys, 'Nexus']).size).toBe(5)
})
