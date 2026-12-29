import { beforeEach, expect, it, vi } from 'vitest'
import { GatewayError } from '../gateway'
import type { Rest } from './api'
import handlers from './connections'

const post = vi.fn()
const start = (params: object) => handlers['connections.oauth']!(params, { post } as unknown as Rest)
const url = 'https://accounts.example/approve'
beforeEach(() => void post.mockReset())

it('asks for several connectors with one approval', async () => {
  post.mockResolvedValue({ authorizeUrl: url })
  expect(await start({ connector: 'gmail', with: ['google-drive'] })).toEqual({ url })
  expect(post.mock.calls).toEqual([['/v1/connections/gmail/oauth', { scope: 'user', with: ['google-drive'] }]])
})
it('asks an older server for the first one alone, and nobody again after any other refusal', async () => {
  post.mockRejectedValueOnce(new GatewayError('only scope', 400, 'bad_request', null)).mockResolvedValue({ authorizeUrl: url })
  expect(await start({ connector: 'gmail', with: ['google-drive'] })).toEqual({ url })
  expect(post.mock.calls[1]).toEqual(['/v1/connections/gmail/oauth', { scope: 'user' }])
  post.mockReset().mockRejectedValue(new GatewayError('no', 403, 'connector_disabled', null))
  await expect(start({ connector: 'gmail', with: ['google-drive'] })).rejects.toThrow('no')
  expect(post).toHaveBeenCalledOnce()
})
it("says that a server without the service's sign-in has none, and not which settings it lacks", async () => {
  post.mockRejectedValue(new GatewayError('set SLACK_OAUTH_CLIENT_ID', 503, 'not_configured', null))
  await expect(start({ connector: 'slack' })).rejects.toThrow("It isn't available on this Nexus server yet.")
})
