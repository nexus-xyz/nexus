import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { type Gateway, GatewayError } from '@shared/gateway'
import { asksOnce } from './absent'

const kept = new Map<string, string>()
beforeEach(() => {
  kept.clear()
  vi.useFakeTimers()
  vi.stubGlobal('localStorage', { getItem: (key: string) => kept.get(key) ?? null, setItem: (key: string, value: string) => void kept.set(key, value) })
})
afterEach(() => (vi.unstubAllGlobals(), vi.useRealTimers()))

/** A page's Gateway, and what it was asked. */
function page(answer: () => unknown) {
  const get = vi.fn(async () => answer())
  const gateway = { get } as unknown as Gateway
  asksOnce(gateway)
  return { gateway, get }
}
const refuse = (status: number) => () => {
  throw new GatewayError('No.', status, null, null)
}

it('asks an older server once a day, over all pages', async () => {
  const first = page(refuse(404))
  await expect(first.gateway.get('/v1/client-notices')).rejects.toMatchObject({ status: 404 })
  await expect(first.gateway.get('/v1/client-notices')).rejects.toMatchObject({ status: 404 })
  expect(first.get).toHaveBeenCalledTimes(1)

  const next = page(() => ({ notices: [] }))
  await expect(next.gateway.get('/v1/client-notices')).rejects.toMatchObject({ status: 404 })
  expect(next.get).not.toHaveBeenCalled()
  // The other one is asked for itself.
  await next.gateway.get('/v1/plan-logins')
  expect(next.get).toHaveBeenCalledTimes(1)

  vi.advanceTimersByTime(86_400_000)
  expect(await next.gateway.get('/v1/client-notices')).toEqual({ notices: [] })
})

it('remembers no other refusal, and nothing of another call', async () => {
  const down = page(refuse(503))
  await expect(down.gateway.get('/v1/plan-logins')).rejects.toMatchObject({ status: 503 })
  await expect(down.gateway.get('/v1/plan-logins')).rejects.toMatchObject({ status: 503 })
  expect(down.get).toHaveBeenCalledTimes(2)
  const missing = page(refuse(404))
  await expect(missing.gateway.get('/v1/projects/one')).rejects.toMatchObject({ status: 404 })
  await expect(missing.gateway.get('/v1/projects/one')).rejects.toMatchObject({ status: 404 })
  expect(missing.get).toHaveBeenCalledTimes(2)
})
