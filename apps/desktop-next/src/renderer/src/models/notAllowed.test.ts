import { expect, it, vi } from 'vitest'

const has = { localEngine: true, folderPicker: true, withoutAccount: true, desktop: true }
vi.mock('@/services/platform', () => ({ platform: () => ({ has }), call: async () => {} }))
vi.mock('@/services/core', () => ({ reconnectCore: vi.fn() }))

it('is as on the website once no session may be on this computer, and starts over one time', async () => {
  const { setLocal, useConnection } = await import('./connection')
  const { useScopeEpoch, usePerson } = await import('./scope')
  setLocal({ state: 'starting', error: null })
  expect([has.localEngine, useScopeEpoch.getState()]).toEqual([true, 0])
  setLocal({ state: 'not-allowed', error: null })
  setLocal({ state: 'not-allowed', error: null })
  expect(has).toEqual({ localEngine: false, folderPicker: false, withoutAccount: false, desktop: true })
  // The same person: what they typed meanwhile stays.
  expect([useScopeEpoch.getState(), usePerson.getState(), useConnection.getState().state]).toEqual([1, 0, 'not-allowed'])
})
