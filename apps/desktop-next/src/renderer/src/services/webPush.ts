import { call } from './platform'
import { forget, readJson, writeJson } from './persist'

// Push notifications of the website in this browser, which come even when Nexus is closed. The browser's subscription
// is the state: there is one, or push is off here. The website's own worker shows them and opens what they are about.

const WORKER = '/push-worker.js'
const SCOPE = '/app'
/** The device at Nexus that this browser is, and for which subscription. */
const DEVICE = 'webPush.device'

/** `blocked`: in the browser's settings for this site. `none`: this browser or this Nexus has no push. */
export type WebPush = 'on' | 'off' | 'blocked' | 'none'

const able = () => 'serviceWorker' in navigator && 'PushManager' in window && 'Notification' in window
const current = async () => (await navigator.serviceWorker.getRegistration(SCOPE))?.pushManager.getSubscription() ?? null

export function keyBytes(key: string): Uint8Array<ArrayBuffer> {
  const text = atob(key.replace(/-/g, '+').replace(/_/g, '/'))
  const bytes = new Uint8Array(new ArrayBuffer(text.length))
  for (let at = 0; at < text.length; at++) bytes[at] = text.charCodeAt(at)
  return bytes
}

/** Whether it was made with this key. Nexus can no longer send to one of an older key. */
function fits(one: PushSubscription, key: string): boolean {
  const [has, wants] = [new Uint8Array(one.options.applicationServerKey ?? new ArrayBuffer(0)), keyBytes(key)]
  return has.length === wants.length && has.every((byte, at) => byte === wants[at])
}

/** With a worker that runs: the browser refuses a subscription while its worker still installs. */
async function worker(): Promise<ServiceWorkerRegistration> {
  const made = await navigator.serviceWorker.register(WORKER, { scope: SCOPE })
  const next = made.installing ?? made.waiting
  if (made.active || !next) return made
  await new Promise<void>((resolve, reject) => {
    const look = () => {
      if (next.state === 'activated') resolve()
      if (next.state === 'redundant') reject(new Error('Your browser did not start notifications. Try again.'))
    }
    next.addEventListener('statechange', look)
    look()
  })
  return made
}

/** Makes this browser the person's, in the organization that is open. Again and again is fine. */
async function join(key: string): Promise<void> {
  const old = await current()
  const keeps = old && fits(old, key)
  if (old && !keeps) await old.unsubscribe()
  const one = keeps ? old : await (await worker()).pushManager.subscribe({ userVisibleOnly: true, applicationServerKey: keyBytes(key) })
  try {
    const id = await call('notifications.addBrowser', { token: JSON.stringify(one.toJSON()) })
    writeJson(DEVICE, { id, endpoint: one.endpoint })
  } catch (error) {
    // One that was there before stays: Nexus may only be away.
    if (!keeps) await one.unsubscribe()
    throw error
  }
}

let last: Promise<unknown> = Promise.resolve()
/** One after the other, so that the look at the start never undoes what the person just chose. */
function inTurn<T>(work: () => Promise<T>): Promise<T> {
  const mine = last.then(work, work)
  last = mine.catch(() => undefined)
  return mine
}

export const webPush = () =>
  inTurn(async (): Promise<WebPush> => {
    if (!able() || !(await call('notifications.pushKey'))) return 'none'
    if (Notification.permission === 'denied') return 'blocked'
    return Notification.permission === 'granted' && (await current()) ? 'on' : 'off'
  })

/** From a click: the browser asks the person only then, so this asks before it waits for anything. */
export function setWebPush(on: boolean): Promise<void> {
  const asked = on && Notification.permission === 'default' ? Notification.requestPermission() : undefined
  return inTurn(async () => {
    if (on) {
      await asked
      if (Notification.permission !== 'granted') return
      const key = await call('notifications.pushKey')
      if (key) await join(key)
      return
    }
    const one = await current()
    const kept = readJson<{ id?: string; endpoint?: string } | null>(DEVICE, null)
    // It ends here whatever Nexus answers. Nexus then drops a device that the browser no longer takes anything for.
    await one?.unsubscribe()
    forget(DEVICE)
    if (one && kept?.id && kept.endpoint === one.endpoint) await call('notifications.dropBrowser', { id: kept.id })
  })
}

/** When the app opens: this browser belongs to who is signed in now. It asks Nexus nothing where push is off. */
export const renewWebPush = () =>
  inTurn(async () => {
    if (!able() || Notification.permission !== 'granted' || !(await current())) return
    const key = await call('notifications.pushKey')
    if (key) await join(key)
  })
