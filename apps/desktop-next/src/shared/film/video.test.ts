import { expect, it } from 'vitest'
import { videoEnabled } from './video'

it.each([undefined, '0', 'true', ''])('keeps Video off when the build receives %j', (value) => {
  expect(videoEnabled(value)).toBe(false)
})

it('accepts an explicit opt-in from the build', () => {
  expect(videoEnabled('1')).toBe(true)
})
