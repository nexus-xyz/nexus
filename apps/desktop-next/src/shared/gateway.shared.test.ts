import { afterEach, expect, test, vi } from 'vitest'
import { Gateway } from './gateway'

const asked: string[] = []
let fail = false
vi.stubGlobal('fetch', async (url: string, { method }: { method: string }) => {
  asked.push(`${method} ${url}`)
  return new Response('{}', { status: fail ? 502 : 200 })
})
afterEach(() => void ((asked.length = 0), (fail = false), vi.useRealTimers()))
const gateway = () => new Gateway({ base: 'https://x', token: 'a', client: 't' })

test('what several features ask at once is one question, for a few seconds', async () => {
  vi.useFakeTimers()
  const g = gateway()
  await Promise.all([g.shared('/v1/orgs/settings'), g.shared('/v1/orgs/settings')])
  await g.shared('/v1/orgs/settings')
  await g.post('/v1/presence')
  await g.shared('/v1/orgs/settings')
  expect(asked.filter((one) => one.startsWith('GET'))).toHaveLength(1)
  vi.advanceTimersByTime(5_000)
  await g.shared('/v1/orgs/settings')
  expect(asked.filter((one) => one.startsWith('GET'))).toHaveLength(2)
})

test('a change, a refusal and another sign-in are asked anew', async () => {
  const g = gateway()
  await g.shared('/v1/tenants/me')
  await g.put('/v1/teams/a', {})
  await g.shared('/v1/tenants/me')
  await g.withToken('b').shared('/v1/tenants/me')
  fail = true
  await expect(g.shared('/v1/spend')).rejects.toThrow()
  fail = false
  await g.shared('/v1/spend')
  expect(asked.filter((one) => one.startsWith('GET'))).toHaveLength(5)
})
