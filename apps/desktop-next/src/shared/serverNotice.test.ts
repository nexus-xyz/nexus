import { expect, test } from 'vitest'
import { serverNotice } from './serverNotice'

const file = (more: object) => JSON.stringify({ message: 'Please update.', ...more })

test('the notice shows on its channels, to the versions it is for, and a broken file shows nothing', () => {
  expect(serverNotice(file({}), '1.2.0', 'stable')).toEqual({ text: 'Please update.', url: undefined, required: false })
  expect(serverNotice(file({ channels: ['beta'] }), '1.2.0', 'stable')).toBeNull()
  expect(serverNotice(file({ min_version: '1.3.0' }), '1.2.0', 'stable')?.required).toBe(true)
  expect(serverNotice(file({ min_version: '1.3.0' }), '1.3.0', 'stable')).toBeNull()
  expect(serverNotice(file({ url: 'https://evil.example/x' }), '1.2.0', 'stable')).toBeNull()
  expect(serverNotice('<html>', '1.2.0', 'stable')).toBeNull()
})
