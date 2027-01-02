import { app, session, type Session } from 'electron'
import { createHash } from 'node:crypto'
import { person } from '../news'
import { plainAgent } from './rules'

// Where websites live: a store of their own, apart from the app's, one for each person. It gives a website nothing of
// the computer: no camera, no place, no USB, no files.

const ready = new Set<string>()
let refused: (contents: Electron.WebContents, name: string) => void = () => {}
/** A page wanted to download something. */
export const onDownload = (listener: typeof refused) => (refused = listener)

/** `who`: the scope whose store it is. A session's Browser keeps the one it began in, also after a switch of organization. */
export function websites(who: string | null = person()): Session {
  // The scope has an email address in it, and the name is a folder on the disk.
  const name = `persist:web-${createHash('sha256').update(who ?? 'nobody').digest('hex').slice(0, 32)}`
  const own = session.fromPartition(name)
  if (ready.has(name)) return own
  ready.add(name)
  const allowed = (permission: string) => permission === 'clipboard-sanitized-write'
  own.setPermissionRequestHandler((_contents, permission, answer) => answer(allowed(permission)))
  own.setPermissionCheckHandler((_contents, permission) => allowed(permission))
  own.setDevicePermissionHandler(() => false)
  own.setDisplayMediaRequestHandler(null)
  own.setUserAgent(plainAgent(own.getUserAgent()))
  own.on('will-download', (event, item, contents) => {
    event.preventDefault()
    refused(contents, item.getFilename())
  })
  return own
}

/**
 * Electron takes one `onBeforeRequest` for each session, so this is the only one of the websites' store. It sees the
 * plain http requests of every page while a sign-in waits (./signIn.ts), and none otherwise. Null: it stops.
 */
export type Loopback = (details: Electron.OnBeforeRequestListenerDetails, answer: (response: Electron.CallbackResponse) => void) => void
let hooked: Session | null = null
export function onLoopback(listener: Loopback | null) {
  // The store it went on, also when another person signed in since.
  hooked?.webRequest.onBeforeRequest(null)
  hooked = null
  if (!listener) return
  hooked = websites()
  hooked.webRequest.onBeforeRequest({ urls: ['http://*/*'] }, listener)
}

export function startWebsites() {
  // No website gets a certificate of the person that names them.
  app.on('select-client-certificate', (event, _contents, _url, _list, answer) => {
    event.preventDefault()
    answer()
  })
}
export async function clearWebsites() {
  const own = websites()
  await Promise.all([own.clearStorageData(), own.clearCache(), own.clearAuthCache()])
}
