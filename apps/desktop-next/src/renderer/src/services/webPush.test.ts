import { beforeEach, expect, it, vi } from 'vitest'
import type * as WebPush from './webPush'

const asked: string[] = []
const { answers } = vi.hoisted(() => ({ answers: {} as Record<string, () => unknown> }))
vi.mock('./platform', () => ({ call: async (name: string) => (asked.push(name), answers[name]?.()) }))

const KEY = 'AQID'
let one: { endpoint: string; options: { applicationServerKey: ArrayBuffer }; toJSON: () => object; unsubscribe: () => Promise<boolean> } | null
const kept = new Map<string, string>()
const subscribe = vi.fn(async ({ applicationServerKey }: { applicationServerKey: Uint8Array<ArrayBuffer> }) => {
  const made = { endpoint: `https://push.test/${asked.length}`, options: { applicationServerKey: applicationServerKey.buffer }, toJSON: () => ({}), unsubscribe: async () => ((one = null), true) }
  return (one = made)
})
const registration = { active: {}, pushManager: { getSubscription: async () => one, subscribe } }
let load: typeof WebPush

beforeEach(async () => {
  one = null
  asked.length = 0
  kept.clear()
  subscribe.mockClear()
  Object.assign(answers, { 'notifications.pushKey': () => KEY, 'notifications.addBrowser': () => 'ndv_1', 'notifications.dropBrowser': () => undefined })
  vi.stubGlobal('window', { PushManager: {}, Notification: {}, addEventListener: () => {} })
  vi.stubGlobal('navigator', { serviceWorker: { register: async () => registration, getRegistration: async () => registration } })
  vi.stubGlobal('Notification', { permission: 'granted' })
  vi.stubGlobal('localStorage', { getItem: (key: string) => kept.get(key) ?? null, setItem: (key: string, value: string) => kept.set(key, value), removeItem: (key: string) => kept.delete(key) })
  vi.resetModules()
  load = await import('./webPush')
})

it('turns on, stays on, and drops the same device when it is turned off', async () => {
  expect(await load.webPush()).toBe('off')
  await load.setWebPush(true)
  expect(await load.webPush()).toBe('on')
  expect(kept.get('nexus.webPush.device')).toContain('ndv_1')
  await load.setWebPush(false)
  expect(asked.at(-1)).toBe('notifications.dropBrowser')
  expect([await load.webPush(), kept.size]).toEqual(['off', 0])
})

it('leaves no subscription behind when Nexus did not take a new one, and keeps one that was there', async () => {
  answers['notifications.addBrowser'] = () => Promise.reject(new Error('away'))
  await expect(load.setWebPush(true)).rejects.toThrow('away')
  expect(one).toBeNull()
  answers['notifications.addBrowser'] = () => 'ndv_1'
  await load.setWebPush(true)
  answers['notifications.addBrowser'] = () => Promise.reject(new Error('away'))
  await expect(load.renewWebPush()).rejects.toThrow('away')
  expect(one).not.toBeNull()
})

it('is off in the browser even when Nexus does not answer', async () => {
  await load.setWebPush(true)
  answers['notifications.dropBrowser'] = () => Promise.reject(new Error('away'))
  await expect(load.setWebPush(false)).rejects.toThrow('away')
  expect(await load.webPush()).toBe('off')
})

it('starts again with a new key, and asks nothing where it is off', async () => {
  await load.renewWebPush()
  expect(asked).toEqual([])
  await load.setWebPush(true)
  answers['notifications.pushKey'] = () => 'BAUG'
  await load.renewWebPush()
  expect(subscribe).toHaveBeenCalledTimes(2)
})

it('says why there is none', async () => {
  answers['notifications.pushKey'] = () => null
  expect(await load.webPush()).toBe('none')
  answers['notifications.pushKey'] = () => KEY
  vi.stubGlobal('Notification', { permission: 'denied' })
  expect(await load.webPush()).toBe('blocked')
})
