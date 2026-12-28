import { expect, test } from 'vitest'
import { Gateway, GatewayError } from '../../gateway'
import library from './calls'

test('a Nexus that makes no pictures is asked for one only once', async () => {
  let asked = 0
  const rest = Object.assign(Object.create(Gateway.prototype), {
    file: async () => {
      asked++
      throw new GatewayError('No pictures here.', 503, 'poster_not_configured', null)
    },
  }) as Gateway
  const preview = (page: string) => library['library.preview']!({ page, version: 1, format: 'html', outside: false }, rest)
  expect(await preview('a')).toBeNull()
  expect(await preview('b')).toBeNull()
  expect(asked).toBe(1)
})
