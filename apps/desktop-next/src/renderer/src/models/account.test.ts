import { expect, it, vi } from 'vitest'
import type { AuthState } from '@shared/contract'

const reconnect = vi.hoisted(() => vi.fn())
vi.mock('@/services/platform', () => ({ call: async () => null, platform: () => ({ has: {} }) }))
vi.mock('@/services/core', () => ({ reconnectCore: reconnect }))
const { goesWithout, scopeKey, setAuth, standingOf } = await import('./account')
const { useScopeEpoch } = await import('./scope')

const out = (more: object = {}): AuthState => ({ status: 'signed-out', ...more })

it('tells no account from an expired one', () => {
  expect([out({ none: true }), out({ expired: true }), out({ noAccess: true }), out(), { status: 'checking' } as const].map(standingOf)).toEqual(['none', 'expired', 'no-access', 'out', 'checking'])
})

it('nothing of a signed-out window goes along when the person goes on without an account', () => {
  setAuth(out({ expired: true }))
  const [epoch, scope] = [useScopeEpoch.getState(), scopeKey()]
  setAuth(out({ none: true }))
  expect(goesWithout()).toBe(true)
  expect(useScopeEpoch.getState()).toBe(epoch + 1)
  expect(scopeKey()).not.toBe(scope)
  expect(reconnect).toHaveBeenCalled()
})
