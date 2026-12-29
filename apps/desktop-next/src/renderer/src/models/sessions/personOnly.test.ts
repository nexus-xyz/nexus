import { beforeEach, expect, it, vi } from 'vitest'

const host = vi.hoisted(() => ({ calls: [] as string[], ends: [] as { done(): void; fail(error: Error): void }[] }))
vi.mock('@/services/platform', () => ({
  platform: () => ({ has: {} }),
  call: (name: string) => {
    host.calls.push(name)
    return name === 'auth.signIn' ? new Promise<void>((done, fail) => host.ends.push({ done, fail })) : Promise.resolve()
  },
}))
vi.mock('@/services/core', () => ({ reconnectCore: () => {}, newKey: () => 'k' }))
vi.mock('./lists', () => ({ useSessionRow: () => undefined }))

const { cancelSignInOnceMore, isPersonOnly, markPersonOnly, signInOnceMore, useSigningInAgain } = await import('./personOnly')
const { useNotices } = await import('../notices')
const waits = () => useSigningInAgain.getState()

beforeEach(() => {
  host.calls = []
  host.ends = []
  useNotices.setState([], true)
})

it('a cancelled sign-in frees the button at once, says nothing, and does not end the next one', async () => {
  markPersonOnly('s')
  const first = signInOnceMore()
  expect(waits()).toBe(true)
  cancelSignInOnceMore()
  expect(waits()).toBe(false)
  expect(host.calls).toEqual(['auth.signIn', 'auth.cancel'])
  const second = signInOnceMore()
  host.ends[0]!.fail(new Error("Error invoking remote method 'call': Error: Sign-in cancelled."))
  await first
  expect(waits()).toBe(true)
  expect(useNotices.getState()).toEqual([])
  expect(isPersonOnly('s')).toBe(true)
  host.ends[1]!.done()
  await second
  expect(isPersonOnly('s')).toBe(false)
})

it('says why a sign-in failed', async () => {
  const signs = signInOnceMore()
  host.ends[0]!.fail(new Error('Signing in took too long. Try again.'))
  await signs
  expect(useNotices.getState()).toMatchObject([{ title: "Couldn't sign in", tone: 'error' }])
  expect(waits()).toBe(false)
})
