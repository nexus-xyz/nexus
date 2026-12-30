import { expect, it, vi } from 'vitest'

// A window opened with `?interface=default` (Restore default interface, src/main/defaultInterface.ts) shows no proposal.
vi.stubGlobal('location', { search: '?interface=default', href: 'app://nexus/index.html?interface=default#/' })

const { defaultInterface } = await import('@/models/interface')
const { answer } = await import('./commands')
const { useShown } = await import('./shown')

it('refuses a proposal by its code, with no change_id, and shows nothing', async () => {
  expect(defaultInterface).toBe(true)
  const refused = await answer('propose_interface', { change: { dark: { main: '#101014' } }, why: 'Calmer.' })
  expect(refused).toEqual({ ok: { shown: false, refusals: [{ code: 'default_interface', at: '', message: expect.any(String) }] } })
  expect(refused).not.toHaveProperty('ok.change_id')
  expect(useShown.getState().shown).toBeNull()
  expect(await answer('read_interface', {})).toEqual({ ok: { worn: null, pending: false } })
})
