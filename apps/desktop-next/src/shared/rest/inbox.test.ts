import { describe, expect, it } from 'vitest'
import { GatewayError } from '../gateway'
import type { Rest } from './api'
import inbox from './inbox'

const refusing = (status: number) => ({ get: () => Promise.reject(new GatewayError('no', status, null, null)) }) as unknown as Rest

describe('inbox', () => {
  it('says a Gateway without an inbox has none, and keeps other failures', async () => {
    await expect(inbox['inbox.list']!({}, refusing(404))).resolves.toEqual({ items: [], nextCursor: '', unavailable: true })
    await expect(inbox['inbox.list']!({}, refusing(500))).rejects.toThrow('no')
  })
})
