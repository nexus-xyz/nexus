import { app, BrowserWindow, type IpcMainInvokeEvent } from 'electron'
import type { WebApi, WebSay, WebState } from '@shared/contract'
import type { HostToMain } from '@shared/ipc'
import { tell } from '../host'
import type { Handlers } from '../ipc'
import { log } from '../log'
import { onNews, person } from '../news'
import { Deleted } from '../news-rules'
import { quitting } from '../quit'
import { ask, pageWindow, send, sendAll } from '../windows'
import { Agent } from './agent'
import { Browser, type Hooks } from './browser'
import { pickOnPage } from './page'
import { clearWebsites, onDownload, startWebsites } from './partition'
import { jpegOf } from './picture'
import { addressOf, SLEEPS_AFTER } from './rules'
import { forgetPages, savedPages, savePages } from './saved'
import { servers } from './servers'
import { endSignIn, openSignIn } from './signIn'

// The Browser of each session, and what pages and agents ask of it.

interface One {
  browser: Browser
  agent: Agent
}
const all = new Map<string, One>()
/** The windows that show something of a session's Browser. */
const watching = new Map<string, Set<BrowserWindow>>()
const keys = new WeakMap<BrowserWindow, Set<string>>()
const followed = new WeakSet<BrowserWindow>()

function unwatch(win: BrowserWindow, session: string) {
  const set = watching.get(session)
  set?.delete(win)
  if (set?.size === 0) watching.delete(session)
}
/** One listener for each window, however many sessions it goes through. Its watches end with it, and with its page. */
function follow(win: BrowserWindow) {
  if (followed.has(win)) return
  followed.add(win)
  const drop = () => [...watching.keys()].forEach((session) => unwatch(win, session))
  win.once('closed', drop)
  win.webContents.on('did-start-navigation', ({ isMainFrame, isSameDocument }) => void (isMainFrame && !isSameDocument && drop()))
}

const EMPTY: Omit<WebState, 'session'> = { tabs: [], active: null, closed: 0, holder: null, agent: { allowed: false, paused: false, doing: null, handOver: null } }
/** The session's Browser, if it has one: also the pages that an earlier run left. */
const had = (session: string) => all.get(session) ?? (savedPages(session) ? open(session) : undefined)
const stateFor = (session: string, win: BrowserWindow | null): WebState => had(session)?.browser.state(win) ?? { ...EMPTY, session }
const watchers = (session: string) => [...(watching.get(session) ?? [])].filter((win) => !win.isDestroyed())

const hooks: Hooks = {
  changed(browser) {
    keepPages(browser)
    for (const win of watchers(browser.session)) send(win, 'app.web.changed', browser.state(win))
  },
  notice(browser, text) {
    const { holder, session } = browser
    for (const win of holder ? [holder] : watchers(session)) send(win, 'app.web.notice', { session, text })
  },
  key: (browser, input) => key(browser, input),
}

/**
 * A new tab has no address to keep, and a sign-in's address is good for one go. On the way out the pages close by
 * themselves, and what is kept stays.
 */
function keepPages({ session, tabs, active, who }: Browser, last = false) {
  if (quitting() && !last) return
  const pages = tabs.filter(({ url, person }) => url && !person)
  savePages(session, pages.length ? { urls: pages.map(({ url }) => url), active: Math.max(0, active ? pages.indexOf(active) : 0) } : undefined, who)
}

function open(session: string): One {
  const known = all.get(session)
  if (known) return known
  const browser = new Browser(session, hooks)
  const agent = new Agent(
    browser,
    () => {
      // In a window of its own it is there already.
      if (!browser.onScreen && !browser.detached) for (const win of watchers(session)) send(win, 'app.web.wants', { session, what: 'agent' })
    },
    () => tell({ kind: 'stop-session', session }),
  )
  const one = { browser, agent }
  all.set(session, one)
  const saved = savedPages(session)
  if (saved) browser.restore(saved.urls, saved.active)
  return one
}
function end(session: string) {
  const one = all.get(session)
  if (!one) return
  all.delete(session)
  one.agent.revoke()
  one.browser.end()
  // Nothing of it, also not its kept pages: those would open it again (`had`), for the person before.
  for (const win of watchers(session)) send(win, 'app.web.changed', { ...EMPTY, session })
}
/** Another person: nothing of the last one stays open. */
export function endBrowsers() {
  for (const session of [...all.keys()]) end(session)
}

// ---- The agent -------------------------------------------------------------------------------------------------

const running = new Map<string, AbortController>()
export function runTool({ id, session, tool, args, feature }: Extract<HostToMain, { kind: 'tool' }>) {
  if (feature === 'signIn') {
    const { browser } = open(session)
    return openSignIn(id, browser, args, (reply) => tell({ kind: 'tool-answer', id, answer: 'answer' in reply ? reply.answer : undefined, ...('error' in reply && { error: reply.error }) }), () => reveal(browser))
  }
  const over = new AbortController()
  running.set(id, over)
  const { agent } = open(session)
  agent
    .run(tool, typeof args === 'object' && args !== null ? args : {}, over.signal)
    .catch((error: unknown) => ({ error: error instanceof Error ? error.message : 'The browser could not do that.' }))
    .then((answer) => {
      running.delete(id)
      if (!over.signal.aborted) tell({ kind: 'tool-answer', id, answer })
    })
    .catch((error: Error) => log('error', `a browser tool: ${error.message}`))
}
export function endTool(id: string) {
  running.get(id)?.abort()
  endSignIn(id)
}

/** The person has to see the Browser: its own window comes forward, or the session's window shows it beside the session. */
function reveal(browser: Browser) {
  const { session, holder, detached } = browser
  if (detached && holder && !holder.isDestroyed()) {
    if (holder.isMinimized()) holder.restore()
    holder.show()
    holder.focus()
    return
  }
  sendAll('app.web.wants', { session, what: 'show' })
  ask({ kind: 'path', path: `/session/${encodeURIComponent(session)}` })
}

// ---- Keys while a website has the keyboard ---------------------------------------------------------------------

const mac = process.platform === 'darwin'
const LETTERS: Record<string, (browser: Browser) => void> = {
  'Mod+T'(browser) {
    browser.newTab(null)
    address(browser)
  },
  'Mod+W': (browser) => browser.active && browser.close(browser.active),
  'Mod+R': (browser) => browser.act('reload'),
  F5: (browser) => browser.act('reload'),
  'Mod+Shift+T': (browser) => browser.act('reopen'),
  'Mod+L': (browser) => address(browser),
  [mac ? 'Mod+[' : 'Alt+ArrowLeft']: (browser) => browser.act('back'),
  [mac ? 'Mod+]' : 'Alt+ArrowRight']: (browser) => browser.act('forward'),
}
function address({ holder, session }: Browser) {
  if (!holder) return
  holder.webContents.focus()
  send(holder, 'app.web.wants', { session, what: 'address' })
}
function key(browser: Browser, { control, meta, alt, shift, key: pressed }: Electron.Input): boolean {
  const mod = mac ? meta : control
  const name = [mod && 'Mod', alt && 'Alt', shift && 'Shift', pressed.length === 1 ? pressed.toUpperCase() : pressed].filter(Boolean).join('+')
  const own = Object.hasOwn(LETTERS, name) ? LETTERS[name] : undefined
  if (own) {
    own(browser)
    return true
  }
  const { holder } = browser
  if (!holder || !mod || !keys.get(holder)?.has(name)) return false
  // The app's page gets the same key, and does with it what it does with its own.
  holder.webContents.focus()
  const modifiers = [mac ? 'meta' : 'control', ...(alt ? ['alt'] : []), ...(shift ? ['shift'] : [])] as NonNullable<Electron.KeyboardInputEvent['modifiers']>
  holder.webContents.sendInputEvent({ type: 'keyDown', keyCode: pressed, modifiers })
  holder.webContents.sendInputEvent({ type: 'keyUp', keyCode: pressed, modifiers })
  return true
}

// ---- What a page asks ------------------------------------------------------------------------------------------

const windowOf = ({ sender }: IpcMainInvokeEvent) => BrowserWindow.fromWebContents(sender)
/** The session a Browser window is for. It gets no other one. */
const only = new WeakMap<BrowserWindow, string>()
function sessionOf(params: unknown, event: IpcMainInvokeEvent): string {
  const session = (params as { session?: unknown } | null)?.session
  const win = windowOf(event)
  const own = win && only.get(win)
  if (typeof session !== 'string' || !session || session.length > 200 || (own && own !== session)) throw new Error('There is no such session.')
  return session
}
const known = (params: unknown, event: IpcMainInvokeEvent) => all.get(sessionOf(params, event))
const count = (value: unknown) => (typeof value === 'number' && Number.isFinite(value) ? Math.max(-20_000, Math.min(20_000, value)) : 0)

/** The Browser in a window of its own. */
function detach(browser: Browser) {
  const { session } = browser
  const win = pageWindow('browser', { width: 1_120, height: 800, minWidth: 480, minHeight: 360, title: 'Browser', autoHideMenuBar: true }, `?surface=browser&session=${encodeURIComponent(session)}`)
  only.set(win, session)
  win.once('ready-to-show', () => win.show())
  browser.hold(win, true)
}

export const webHandlers: Handlers<keyof WebApi> = {
  'app.web.watch': (params, event) => {
    const session = sessionOf(params, event)
    const win = windowOf(event)
    if (!win) return null
    if (params.on !== true) {
      unwatch(win, session)
      return null
    }
    follow(win)
    watching.set(session, (watching.get(session) ?? new Set()).add(win))
    return stateFor(session, win)
  },
  'app.web.place': (params, event) => {
    const one = known(params, event)
    const win = windowOf(event)
    if (!one || !win) return
    const { browser } = one
    if (params.rect === null) {
      if (browser.holder === win) browser.place(null)
      return
    }
    if (!browser.holder) browser.hold(win)
    // The window that has it lets go first (`app.web.hold`).
    if (browser.holder !== win) return
    const zoom = event.sender.getZoomFactor()
    const { rect, view, fills } = params
    browser.place({
      rect: { x: count(rect?.x) * zoom, y: count(rect?.y) * zoom, width: count(rect?.width) * zoom, height: count(rect?.height) * zoom },
      view: { width: count(view?.width) * zoom, height: count(view?.height) * zoom },
      fills: fills === true,
    })
  },
  'app.web.still': async (params, event) => {
    const { active } = known(params, event)?.browser ?? {}
    const picture = active && (await known(params, event)!.browser.picture(active).catch(() => null))
    return picture && !picture.isEmpty() ? `data:image/jpeg;base64,${picture.toJPEG(85).toString('base64')}` : null
  },
  'app.web.hold': (params, event) => {
    const session = sessionOf(params, event)
    const win = windowOf(event)
    const { browser } = open(session)
    if (!win) return
    const own = browser.detached ? browser.holder : null
    if (params.where === 'detached') {
      if (own) own.focus()
      else detach(browser)
      return
    }
    if (win === own) {
      browser.hold(null)
      ask({ kind: 'path', path: `/session/${encodeURIComponent(session)}` })
      for (const other of watchers(session)) if (other !== win) send(other, 'app.web.wants', { session, what: 'show' })
    } else browser.hold(win)
    own?.destroy()
  },
  'app.web.open': (params, event) => {
    const url = typeof params.address === 'string' ? addressOf(params.address) : null
    if (!url) return false
    const { browser } = open(sessionOf(params, event))
    if (params.newTab === true || !browser.active) return browser.newTab(url) !== null
    browser.go(browser.active, url)
    return true
  },
  'app.web.act': (params, event) => {
    if (['back', 'forward', 'reload', 'stop', 'reopen'].includes(params.act)) known(params, event)?.browser.act(params.act)
  },
  'app.web.select': (params, event) => {
    const { browser } = known(params, event) ?? {}
    const tab = browser?.find(params.tab)
    if (tab) browser!.select(tab)
  },
  'app.web.close': (params, event) => {
    const { browser } = known(params, event) ?? {}
    const tab = browser?.find(params.tab)
    if (tab) browser!.close(tab)
  },
  'app.web.newTab': (params, event) => void open(sessionOf(params, event)).browser.newTab(null),
  'app.web.screenshot': async (params, event) => {
    const { browser } = known(params, event) ?? {}
    if (!browser?.active) return null
    const picture = await browser.picture(browser.active)
    return picture.isEmpty() ? null : jpegOf(picture, 4_000_000)
  },
  'app.web.console': (params, event) => known(params, event)?.browser.active?.logs ?? [],
  'app.web.pick': async (params, event) => {
    const tab = known(params, event)?.browser.active
    if (!tab?.url) return null
    const { url } = tab
    if (params.on === true) tab.contents.focus()
    const picked = await pickOnPage(tab, params.on === true)
    return picked && { url, ...picked }
  },
  'app.web.servers': ({ urls }) => servers(urls),
  'app.web.clear': async () => {
    endBrowsers()
    forgetPages()
    await clearWebsites()
  },
  'app.web.keys': ({ keys: named }, event) => {
    const win = windowOf(event)
    if (win && Array.isArray(named)) keys.set(win, new Set(named.filter((name) => typeof name === 'string' && /^Mod\+/.test(name) && !/^Mod\+[ACVXZYF]$/.test(name)).slice(0, 200)))
  },
  'app.web.say': (params) => {
    const session = typeof params.session === 'string' ? params.session : ''
    const one = all.get(session)
    const { say } = params
    if (!one) return
    if (say === 'show') return ask({ kind: 'path', path: `/session/${encodeURIComponent(session)}` })
    const known: WebSay[] = ['pause', 'resume', 'take-over', 'stop']
    if (known.includes(say)) one.agent.say(say)
  },
}

export function startBrowsers() {
  startWebsites()
  onDownload((contents, name) => {
    const one = [...all.values()].find(({ browser }) => browser.owns(contents))
    if (one) hooks.notice(one.browser, `The Browser does not download files${name ? `: ${name.slice(0, 100)}` : ''}. Open the page in your own browser for that.`)
  })
  // Before the windows close, once: a page that moved on a moment ago is not written yet.
  let left = false
  app.on('before-quit', () => {
    if (left || !quitting()) return
    left = true
    for (const { browser } of all.values()) if (browser.tabs.every(({ contents }) => contents && !contents.isDestroyed())) keepPages(browser, true)
  })
  const deleted = new Deleted()
  onNews((news) =>
    deleted.read(news, person()).forEach((session) => {
      // Only a list of its own organization says that a session is gone. Right after a switch to another organization of
      // the person's, the engine's list is still that of the one left, whole, and then the new one's, which does not
      // have the session: its Browser stays for the way back.
      const one = all.get(session)
      if (one && one.browser.who !== person()) return
      savePages(session, undefined)
      end(session)
    }),
  )
  // The test of it cannot wait half an hour.
  const after = Number(process.env.NEXUS_BROWSER_SLEEP_MS) || SLEEPS_AFTER
  setInterval(() => all.forEach(({ browser }) => browser.sleep(after)), Math.min(after, 60_000))
}
