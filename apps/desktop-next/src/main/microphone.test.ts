import { EventEmitter } from 'node:events'
import type { IpcMainInvokeEvent, WebContents } from 'electron'
import { beforeEach, describe, expect, it, vi } from 'vitest'

const system = { status: 'granted', asked: 0, touch: true }
vi.mock('electron', () => ({
  app: { isPackaged: true, on: vi.fn(), getPath: () => '/nowhere' },
  systemPreferences: {
    getMediaAccessStatus: () => system.status,
    askForMediaAccess: async () => (system.asked++, false),
    canPromptTouchID: () => system.touch,
    promptTouchID: async () => {
      throw new Error('cancelled')
    },
  },
}))

const { microphoneHandlers, mixers } = await import('./microphone')
const { permits, trust } = await import('./security')

let next = 1
function page(surface?: 'app' | 'panel') {
  const contents = Object.assign(new EventEmitter(), { id: next++, isDestroyed: () => false }) as unknown as WebContents
  if (surface) trust(contents, surface)
  return contents
}
const from = (sender: WebContents) => ({ sender }) as IpcMainInvokeEvent
const SOUND = { requestingUrl: 'app://nexus/index.html', isMainFrame: true, mediaTypes: ['audio'] }
const on = (platform: string) => Object.defineProperty(process, 'platform', { value: platform })

beforeEach(() => {
  on('linux')
  Object.assign(system, { status: 'granted', asked: 0, touch: true })
})

describe('the microphone', () => {
  it("is the app's own page's, from the moment the person asks until it is done", async () => {
    const own = page('app')
    expect(permits(own, 'media', SOUND)).toBe(false)
    expect(await microphoneHandlers['app.microphone.ask']({}, from(own))).toBe(true)
    expect(permits(own, 'media', SOUND)).toBe(true)
    // Chromium's check has the one kind it is about.
    expect(permits(own, 'media', { requestingUrl: 'app://nexus/', isMainFrame: true, mediaType: 'audio' })).toBe(true)
    await microphoneHandlers['app.microphone.done'](undefined, from(own))
    expect(permits(own, 'media', SOUND)).toBe(false)
  })

  it('is never for a camera, a frame, another address, another window or another permission', async () => {
    const own = page('app')
    await microphoneHandlers['app.microphone.ask']({}, from(own))
    for (const mediaTypes of [['video'], ['audio', 'video'], []]) expect(permits(own, 'media', { ...SOUND, mediaTypes })).toBe(false)
    expect(permits(own, 'media', { ...SOUND, mediaTypes: undefined, mediaType: 'unknown' })).toBe(false)
    expect(permits(own, 'media', { ...SOUND, isMainFrame: false })).toBe(false)
    for (const requestingUrl of ['https://example.com/', 'app://nexus.example.com/', undefined]) expect(permits(own, 'media', { ...SOUND, requestingUrl })).toBe(false)
    expect(permits(page('app'), 'media', SOUND)).toBe(false)
    expect(permits(null, 'media', SOUND)).toBe(false)
    for (const permission of ['geolocation', 'display-capture', 'notifications', 'speaker-selection']) expect(permits(own, permission, SOUND)).toBe(false)

    // A page that main does not trust gets nothing, also after it asked.
    const strange = page()
    await microphoneHandlers['app.microphone.ask']({}, from(strange))
    expect(permits(strange, 'media', SOUND)).toBe(false)
  })

  it('goes when the page loads again, not when it moves inside itself', async () => {
    const own = page('app')
    await microphoneHandlers['app.microphone.ask']({}, from(own))
    own.emit('did-start-navigation', { isMainFrame: true, isSameDocument: true })
    own.emit('did-start-navigation', { isMainFrame: false, isSameDocument: false })
    expect(permits(own, 'media', SOUND)).toBe(true)
    own.emit('did-start-navigation', { isMainFrame: true, isSameDocument: false })
    expect(permits(own, 'media', SOUND)).toBe(false)
  })

  it('stays off when the system says no, and a list of names asks nothing', async () => {
    on('darwin')
    Object.assign(system, { status: 'not-determined' })
    const own = page('app')
    expect(await microphoneHandlers['app.microphone.ask']({ list: true }, from(own))).toBe(true)
    expect(system.asked).toBe(0)
    await microphoneHandlers['app.microphone.done'](undefined, from(own))
    expect(await microphoneHandlers['app.microphone.ask']({}, from(own))).toBe(false)
    expect(system.asked).toBe(1)
    expect(permits(own, 'media', SOUND)).toBe(false)
  })
})

it('asks for a fingerprint only where there is one, and a cancelled question is a no', async () => {
  expect(await microphoneHandlers['app.microphone.confirm'](undefined, from(page('app')))).toBe(false)
  on('darwin')
  expect(await microphoneHandlers['app.microphone.touchId'](undefined, from(page('app')))).toBe(true)
  expect(await microphoneHandlers['app.microphone.confirm'](undefined, from(page('app')))).toBe(false)
})

it("tries the desktop's own sound settings first, then each other mixer once", () => {
  const names = (desktop: string) => mixers(desktop).map(([name]) => name)
  expect(names('KDE')).toEqual(['systemsettings', 'pavucontrol', 'gnome-control-center'])
  expect(names('ubuntu:GNOME')).toEqual(['gnome-control-center', 'pavucontrol', 'systemsettings'])
  expect(names('')).toEqual(['pavucontrol', 'systemsettings', 'gnome-control-center'])
})

describe('the whole screen', () => {
  it("is the app's own page's to give to an artifact, and never an artifact's to take", () => {
    const own = page('app')
    expect(permits(own, 'fullscreen', SOUND)).toBe(true)
    expect(permits(own, 'fullscreen', { ...SOUND, isMainFrame: false })).toBe(false)
    expect(permits(own, 'fullscreen', { ...SOUND, requestingUrl: 'https://pages.example/x' })).toBe(false)
    expect(permits(page(), 'fullscreen', SOUND)).toBe(false)
  })
})
