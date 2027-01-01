import { log } from '../log'
import { webUrl } from '../security'
import type { Browser, Tab } from './browser'
import { onLoopback, type Loopback } from './partition'
import { loopback, siteOf } from './rules'

// A sign-in that a command on a cloud machine started, such as `gh auth login --web`. The machine's host asks the app
// to open the page (`uiRequest` of feature `signIn`). It opens in a new tab that is the person's alone (`Tab.person`).
// With a `callback`, the page ends on an address of the cloud machine (`http://localhost:{port}{path}?code=…`). This
// computer must not load that, so the app catches the request of that tab, stops it, and gives it to the host instead.
// A code or a token in it never goes to a log.

/** The largest form that a sign-in page sends back. */
export const MOST_BODY = 64 * 1024
const LOOPBACK = ['localhost', '127.0.0.1', '[::1]']
/** After the caught request fails in the tab, or after this long, the tab shows what happened. */
const FAILS_IN = 1_000

export const CLOSED = 'The person closed the sign-in tab before the sign-in finished.'
const SENT_PAGE = `data:text/html;charset=utf-8,${encodeURIComponent(`<!doctype html><html><head><meta charset="utf-8"><title>Sign-in sent</title>
<style>body{font:16px/1.5 system-ui,sans-serif;color:#222;max-width:32rem;margin:20vh auto;padding:0 1.5rem}h1{font-size:1.25rem}</style></head>
<body><h1>Sign-in sent</h1><p>Nexus sent the sign-in to the command on your cloud machine.</p><p>You can close this tab. Check the terminal to see if the sign-in worked.</p></body></html>`)}`

export interface Callback {
  port: number
  path: string
}
/** What goes back to the host: an answer, or what went wrong in plain words. */
export type Reply = { answer: unknown } | { error: string }
export interface Caught {
  method: string
  url: string
  body?: string
  contentType?: string
}
interface Waiting {
  browser: Browser
  tab: Tab
  contents: number
  callback: Callback
  reply: (reply: Reply) => void
  /** Stops watching the tab. */
  leave: () => void
}

const waiting = new Map<string, Waiting>()

/** The `args` of a `signIn` request, checked. */
export function argsOf(args: unknown): { url: string; callback: Callback | null } | { error: string } {
  const { url, callback } = (typeof args === 'object' && args !== null ? args : {}) as { url?: unknown; callback?: unknown }
  const href = webUrl(url)
  if (!href) return { error: 'The sign-in address must be an http or https address.' }
  if (loopback(href)) return { error: 'The sign-in address is on the cloud machine, so this computer cannot open it.' }
  if (callback === undefined || callback === null) return { url: href, callback: null }
  const { port, path } = (typeof callback === 'object' ? callback : {}) as { port?: unknown; path?: unknown }
  if (typeof port !== 'number' || !Number.isInteger(port) || port < 1 || port > 65_535) return { error: 'The callback port must be a number from 1 to 65535.' }
  if (typeof path !== 'string' || !path.startsWith('/') || path.length > 2_000) return { error: 'The callback path must start with a slash.' }
  return { url: href, callback: { port, path } }
}

/** Whether `url` is the callback: plain http to this computer's name for itself, on its port, at its path or under it. */
export function isCallback(url: string, { port, path }: Callback): boolean {
  if (!URL.canParse(url)) return false
  const at = new URL(url)
  if (at.protocol !== 'http:' || !LOOPBACK.includes(at.hostname) || (Number(at.port) || 80) !== port) return false
  return at.pathname === path || at.pathname.startsWith(path.endsWith('/') ? path : `${path}/`)
}

/** The form a page sent, as text. Null: too large, or not all of it is in memory. */
export function bodyOf(upload: Electron.UploadData[] | undefined): string | null | undefined {
  if (!upload?.length) return undefined
  if (upload.some(({ bytes }) => !bytes)) return null
  const all = Buffer.concat(upload.map(({ bytes }) => bytes))
  return all.length > MOST_BODY ? null : all.toString('utf8')
}

const listener: Loopback = ({ url, method, webContentsId, uploadData, resourceType }, answer) => {
  const found = [...waiting].find(([, one]) => one.contents === webContentsId && isCallback(url, one.callback))
  if (!found) return answer({})
  // The request never leaves this computer.
  answer({ cancel: true })
  const [id, one] = found
  drop(id)
  log('info', 'sign-in: the page sent its callback, which goes to the cloud machine')
  const body = bodyOf(uploadData)
  // A request carries no headers this early, so there is no content type to give.
  if (body === null) one.reply({ error: `The sign-in page sent more than ${MOST_BODY / 1024} KiB, or a file. Nexus did not send it.` })
  else one.reply({ answer: { caught: { method, url, ...(body !== undefined && { body }) } satisfies Caught } })
  if (resourceType === 'mainFrame') showSent(one)
}

function drop(id: string) {
  const one = waiting.get(id)
  if (!one) return
  waiting.delete(id)
  one.leave()
  if (waiting.size === 0) onLoopback(null)
}

/** The stopped request fails in the tab first. What the tab shows next says where the sign-in went. */
function showSent({ browser, tab }: Waiting) {
  const { contents } = tab
  let shown = false
  const show = () => {
    if (shown) return
    shown = true
    clearTimeout(timer)
    contents.off('did-fail-load', failed)
    if (!contents.isDestroyed() && browser.tabs.includes(tab)) browser.go(tab, SENT_PAGE)
  }
  const failed = (_event: unknown, _code: number, _reason: string, _url: string, isMainFrame: boolean) => void (isMainFrame && setImmediate(show))
  const timer = setTimeout(show, FAILS_IN)
  contents.on('did-fail-load', failed)
}

/**
 * Opens the page of request `id` in a new tab of the person, and shows the Browser. Without a callback that is the
 * answer. With one, the answer is the caught callback, or an error when the person closes the tab first.
 */
export function openSignIn(id: string, browser: Browser, args: unknown, reply: (reply: Reply) => void, show: () => void) {
  // The host sends it again after a reconnect: one tab is enough.
  if (waiting.has(id)) return
  const asked = argsOf(args)
  if ('error' in asked) return reply(asked)
  const tab = browser.newTab(null)
  if (!tab) return reply({ error: 'The Browser has too many tabs open. Ask the person to close one, then try again.' })
  tab.person = true
  browser.go(tab, asked.url)
  show()
  log('info', `sign-in: opened a page of ${siteOf(asked.url)}${asked.callback ? ', waiting for its callback' : ''}`)
  if (!asked.callback) return reply({ answer: {} })
  const { contents } = tab
  const closed = () => {
    if (waiting.get(id)?.tab !== tab) return
    drop(id)
    reply({ error: CLOSED })
  }
  contents.once('destroyed', closed)
  waiting.set(id, { browser, tab, contents: contents.id, callback: asked.callback, reply, leave: () => contents.off('destroyed', closed) })
  if (waiting.size === 1) onLoopback(listener)
}

/** The host stopped waiting: its prompt closed. The tab stays open. */
export const endSignIn = (id: string) => drop(id)
