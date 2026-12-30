import { beforeEach, describe, expect, it, vi } from 'vitest'
import type * as Purchase from './purchase'

const server = vi.hoisted(() => ({ sent: [] as { amountUsd: string; key: string }[], answer: async (): Promise<unknown> => ({}), keys: 0, stored: new Map<string, unknown>() }))
vi.mock('@/services/core', () => ({ newKey: () => `k${++server.keys}` }))
vi.mock('@/services/platform', () => ({ call: (method: string, args: { amountUsd: string; key: string }) => (method === 'billing.buyCredits' ? (server.sent.push(args), server.answer()) : Promise.resolve({})) }))
vi.mock('@/services/persist', () => ({
  readJson: (key: string, fallback: unknown) => server.stored.get(key) ?? fallback,
  writeJson: (key: string, value: unknown) => (server.stored.set(key, value), true),
  forget: (key: string) => void server.stored.delete(key),
  keysUnder: (folder: string) => [...server.stored.keys()].filter((key) => key.startsWith(folder)).map((key) => key.slice(folder.length)),
  onOtherWindow: () => {},
}))

const account = await import('@/models/account')
const { resetScope } = await import('@/models/scope')
const signedIn = (user: string, org: string) => {
  account.useAccount.setState({ auth: { status: 'signed-in', account: { gateway: 'https://api.example', user, org } } } as never)
  resetScope()
}
const lost = () => Promise.reject(Object.assign(new Error('No answer.'), { status: 0 }))
const says = (status: number) => () => Promise.reject(Object.assign(new Error('No.'), { status }))
const keys = () => server.sent.map(({ key }) => key)

let purchase: typeof Purchase
/** A new window: what is left is what the device kept. */
const reload = async () => {
  vi.resetModules()
  const again = await import('@/models/account')
  const scope = await import('@/models/scope')
  purchase = await import('./purchase')
  again.useAccount.setState(account.useAccount.getState())
  scope.resetScope()
}
const buy = (amount = '25') => purchase.buyCredits(amount).catch(() => {})

beforeEach(async () => {
  server.sent = []
  server.answer = async () => ({ status: 'credited', url: '' })
  server.stored.clear()
  vi.useRealTimers()
  signedIn('ada', 'acme')
  await reload()
})

describe('a purchase that got no answer', () => {
  it('goes again with the same key, also after a reload, until it is answered', async () => {
    server.answer = lost
    await buy()
    await buy()
    await reload()
    server.answer = async () => ({ status: 'credited', url: '' })
    await buy()
    await buy()
    const [first, second, third, next] = keys()
    expect([second, third]).toEqual([first, first])
    expect(next).not.toBe(first)
  })

  it('blocks another amount until the person checked their receipts', async () => {
    server.answer = lost
    await buy('25')
    await buy('100')
    expect(server.sent).toHaveLength(1)
    purchase.checkedReceipts()
    await buy('100')
    expect(keys()[1]).not.toBe(keys()[0])
  })

  it('is one person’s in one organization', async () => {
    server.answer = lost
    await buy('25')
    signedIn('ada', 'beta')
    await reload()
    await buy('100')
    signedIn('bo', 'acme')
    await reload()
    await buy('100')
    expect(new Set(keys()).size).toBe(3)
  })

  it('is not sent again when Gateway may have forgotten its key', async () => {
    vi.useFakeTimers({ now: 0 })
    server.answer = lost
    await buy()
    vi.setSystemTime(24 * 3_600_000)
    await buy()
    expect(server.sent).toHaveLength(1)
  })
})

describe('an answer', () => {
  it('that refuses the purchase frees the next try to be a new one', async () => {
    server.answer = says(402)
    await buy()
    await buy('50')
    expect(keys()[1]).not.toBe(keys()[0])
  })

  it('that leaves the charge open keeps the key: busy, cut off, or a repeat that is refused', async () => {
    server.answer = lost
    await buy()
    for (const status of [409, 400, 401, 402, 429, 503]) {
      server.answer = says(status)
      await buy()
    }
    expect(new Set(keys()).size).toBe(1)
  })
})
