import { expect, it, vi } from 'vitest'

vi.mock('electron', () => ({ app: { getPath: () => '/made-up', getVersion: () => '0.16.0-beta.1' } }))
const { lookFrom, prefsFrom, shortcutOf } = await import('./earlier')
const { USUAL } = await import('./prefs')

it("the older app's settings of this computer are ours", () => {
  // For good: the largest number the older app writes, as this language reads it.
  const until = 2 ** 63
  const all = prefsFrom({ launchAtLogin: true, keepAgentsRunning: true, shortcut: 'Alt+Shift+KeyN', keepAwake: false, notificationRules: { errors: false, pullRequests: 'off', pausedUntil: until } }, { automaticUpdates: false }, '0.16.0-beta.1', USUAL)
  expect(all).toMatchObject({ openAtLogin: true, keepAgents: true, shortcut: 'Alt+Shift+N', keepAwake: false, updates: { automatic: false, channel: 'beta' }, onboarding: 'done' })
  expect(all.notify).toMatchObject({ failed: false, finished: true, pull: 'off' })
  expect(new Date(all.notify!.pausedUntil!).getTime()).not.toBeNaN()
})
it('nothing set there: its own usual shortcut, and the channel of this version', () => {
  expect(prefsFrom({}, {}, '0.16.0', USUAL)).toMatchObject({ shortcut: 'Alt+Space', updates: { automatic: true, channel: 'stable' }, notify: USUAL.notify })
  expect(prefsFrom({}, { updateChannel: 'beta' }, '0.16.0', USUAL).updates!.channel).toBe('beta')
})
it.each([['Alt+Space', 'Alt+Space'], ['cmdorctrl+shift+k', 'CommandOrControl+Shift+K'], ['ctrl+ArrowUp', 'Control+Up'], ['F5', null], ['x+y+z', null], [7, null]])('the keys %s', (kept, ours) => expect(shortcutOf(kept)).toBe(ours))
it('its look, without what is not one of ours', () => expect(lookFrom({ theme: 'dark', zoom: 9, pinPrompt: true })).toEqual({ theme: 'dark', pinPrompt: true }))
