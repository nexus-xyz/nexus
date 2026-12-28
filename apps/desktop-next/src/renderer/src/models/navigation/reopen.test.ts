import { afterEach, expect, it, vi } from 'vitest'
import { startNavigation, useNavigation } from './journal'
import { defineRoute } from './route'

declare module './route' {
  interface Routes {
    testHome: Record<never, never>
    testSession: { session: string }
  }
}
const View = () => null
defineRoute({ id: 'testHome', path: '/', title: 'New session', component: View })
defineRoute({ id: 'testSession', path: '/test/:session', title: 'Session', component: View })

afterEach(() => vi.unstubAllGlobals())

function open(hash: string) {
  const stored = new Map([['nexus.lastRoute', JSON.stringify('/test/s1')]])
  vi.stubGlobal('localStorage', { getItem: (key: string) => stored.get(key) ?? null, setItem: (key: string, value: string) => stored.set(key, value) })
  vi.stubGlobal('location', { hash, pathname: '/', search: '' })
  vi.stubGlobal('history', { replaceState: () => {} })
  vi.stubGlobal('window', { addEventListener: () => {} })
  startNavigation()
  return useNavigation.getState().route
}

it('opens a window with no address where the person was', () => {
  expect(open('')).toEqual({ name: 'testSession', params: { session: 's1' } })
})

it('goes where an address asks, also New session', () => {
  expect(open('#/').name).toBe('testHome')
  expect(open('#/test/s2')).toEqual({ name: 'testSession', params: { session: 's2' } })
})
