import { BaseWindow, type BrowserWindow, Menu, WebContentsView, clipboard, type NativeImage, type WebContents, type WebContentsViewConstructorOptions } from 'electron'
import { randomUUID } from 'node:crypto'
import { setTimeout as wait } from 'node:timers/promises'
import type { Rect, WebAction, WebAgent, WebState, WebTab } from '@shared/contract'
import { log } from '../log'
import { openOutside, webUrl } from '../security'
import { picture } from '../pictures'
import { isChanged, watchChanges } from './page'
import { person } from '../news'
import { websites } from './partition'
import { mayLoad, maySleep, siteOf } from './rules'

// One session's Browser: its tabs, and the place in a window that shows them. A tab is a view of its own process, with
// no preload and no link to main.

export const MOST_TABS = 20
const MOST_POPUPS = 4
const MOST_CLOSED = 10
/** The state goes to the windows on each change, with the icons in it. */
const MOST_ICON = 50_000
/** A page that never showed still has a size, for the agent's screenshots. */
const UNSEEN = { width: 1280, height: 800 }
/** Drawing a page takes well under a second. */
const PICTURE_MS = 3_000
const PICTURE_TRIES = 6

export interface Log {
  level: string
  text: string
  line: number
  source: string
}
type Closed = Electron.RestoreOptions
/** A page that is not loaded: after a restart, or put to sleep. */
interface Asleep {
  url: string
  title: string
  /** Gone with the app. */
  history?: Closed
}

export class Tab {
  asleep: Asleep | null = null
  /** When it was last on screen. */
  seen = Date.now()
  /** The person wrote or chose something on the page: it would be lost with it. */
  typed = false
  readonly view: WebContentsView
  readonly logs: Log[] = []
  icon: string | null = null
  /** Counts the icons, so that a late one of the page before is not shown. */
  icons = 0
  error: string | null = null
  /** The agent used this tab. Nexus's gate decides what it may do there, at each call (./agent.ts). */
  used = false
  /** The person's alone, such as a sign-in (./signIn.ts): the agent never sees, reads or drives it. Nor what it opens. */
  person = false
  /** The address of a page that did not load. */
  failed: string | null = null

  /** `who`: whose store of websites it uses (./partition.ts): that of its Browser. */
  constructor(who: string | null, options?: WebContentsViewConstructorOptions, readonly id = randomUUID().slice(0, 8)) {
    // A tab that a page opened comes with its web contents, and keeps its link to the opener.
    this.view = new WebContentsView({ ...options, webPreferences: { ...options?.webPreferences, ...pageRules(who) } })
    this.view.setBackgroundColor('#ffffff')
    this.view.setBounds({ x: 0, y: 0, ...UNSEEN })
  }
  get contents() {
    return this.view.webContents
  }
  get url() {
    if (this.asleep) return this.asleep.url
    const url = this.failed ?? this.contents.getURL()
    return url === 'about:blank' ? '' : url
  }
  info(agent: boolean): WebTab {
    if (this.asleep) {
      const { title, history } = this.asleep
      const at = history?.index ?? 0
      return { id: this.id, url: this.url, title, icon: this.icon, loading: false, error: null, back: at > 0, forward: at < (history?.entries.length ?? 0) - 1, agent }
    }
    const { navigationHistory } = this.contents
    return { id: this.id, url: this.url, title: this.contents.getTitle(), icon: this.icon, loading: this.contents.isLoadingMainFrame(), error: this.error, back: navigationHistory.canGoBack(), forward: navigationHistory.canGoForward(), agent }
  }
}
const pageRules = (who: string | null) =>
  ({
    session: websites(who),
    sandbox: true,
    contextIsolation: true,
    nodeIntegration: false,
    nodeIntegrationInSubFrames: false,
    nodeIntegrationInWorker: false,
    webSecurity: true,
    allowRunningInsecureContent: false,
    webviewTag: false,
    navigateOnDragDrop: false,
    safeDialogs: true,
    spellcheck: true,
    // A page never gets the app's bridge, also not one that it opened.
    preload: undefined,
  }) satisfies Electron.WebPreferences

/** Where the pages show: `rect` of a window's page when that was `view` large. */
interface Place {
  rect: Rect
  view: { width: number; height: number }
  fills: boolean
}
export interface Hooks {
  changed(browser: Browser): void
  notice(browser: Browser, text: string): void
  /** A key that belongs to the app around the page. True: the app takes it. */
  key(browser: Browser, input: Electron.Input): boolean
}

/** The page is awake for it (`stayHidden: false`). That opens no window. */
const take = async (tab: Tab): Promise<NativeImage> => {
  const picture = await Promise.race([tab.contents.capturePage(undefined, { stayHidden: false, stayAwake: false }), wait(PICTURE_MS, undefined, { ref: false })])
  if (!picture) throw new Error(`no answer in ${PICTURE_MS} ms`)
  return picture
}

export class Browser {
  tabs: Tab[] = []
  active: Tab | null = null
  holder: BrowserWindow | null = null
  detached = false
  agent: WebAgent = { allowed: false, paused: false, doing: null, handOver: null }
  #place: Place | null = null
  #closed: Closed[] = []
  #popups = new Set<BrowserWindow>()
  #opened: number[] = []
  #soon: NodeJS.Timeout | undefined
  #letGo = () => {}

  /** Whose it is: the person and organization it began in. A switch to another organization of theirs leaves it there. */
  readonly who = person()

  constructor(
    readonly session: string,
    private readonly hooks: Hooks,
  ) {}

  state(win: BrowserWindow | null): WebState {
    return {
      session: this.session,
      tabs: this.tabs.map((tab) => tab.info(tab.used)),
      active: this.active?.id ?? null,
      closed: this.#closed.length,
      holder: !this.holder ? null : this.holder === win ? 'here' : this.detached ? 'detached' : 'elsewhere',
      agent: { ...this.agent, allowed: this.tabs.some(({ used }) => used) },
    }
  }
  /** Many changes in one go are one push. */
  changed() {
    this.#soon ??= setTimeout(() => {
      this.#soon = undefined
      this.hooks.changed(this)
    }, 16)
  }
  find = (id: unknown) => this.tabs.find((tab) => tab.id === id)
  tabOf = (contents: WebContents) => this.tabs.find((tab) => tab.contents === contents)
  owns = (contents: WebContents) => !!this.tabOf(contents) || [...this.#popups].some((popup) => popup.webContents === contents)

  // ---- Tabs ----------------------------------------------------------------------------------------------------

  newTab(url: string | null, { front = true }: { front?: boolean } = {}): Tab | null {
    if (this.tabs.length >= MOST_TABS) {
      this.hooks.notice(this, `${MOST_TABS} tabs are open. Close one to open another.`)
      return null
    }
    const tab = this.#add(new Tab(this.who), front)
    if (url) this.go(tab, url)
    return tab
  }
  #add(tab: Tab, front: boolean): Tab {
    this.#watch(tab)
    this.tabs.splice(this.active ? this.tabs.indexOf(this.active) + 1 : this.tabs.length, 0, tab)
    if (front || !this.active) this.select(tab)
    else this.changed()
    return tab
  }
  select(tab: Tab) {
    const typing = this.active?.contents.isFocused()
    this.active = tab
    this.#show()
    if (typing) tab.contents.focus()
    this.changed()
  }
  go(tab: Tab, url: string) {
    tab.asleep = null
    tab.error = null
    tab.failed = null
    // Why it failed comes with `did-fail-load`.
    void tab.contents.loadURL(url).catch(() => {})
    this.changed()
  }
  close(tab: Tab) {
    const at = this.tabs.indexOf(tab)
    if (at < 0) return
    // A page that closed itself took its history along. A tab of the person alone would come back as anyone's.
    if (!tab.person && !tab.contents.isDestroyed()) {
      const history = tab.asleep ? tab.asleep.history : historyOf(tab)
      if (history?.entries.some(({ url }) => webUrl(url))) this.#closed = [...this.#closed, history].slice(-MOST_CLOSED)
    }
    this.tabs.splice(at, 1)
    if (this.active === tab) {
      this.active = null
      const next = this.tabs[at] ?? this.tabs[at - 1]
      if (next) this.select(next)
    }
    this.#drop(tab)
    this.changed()
  }
  #drop(tab: Tab) {
    if (this.holder && !this.holder.isDestroyed()) this.holder.contentView.removeChildView(tab.view)
    if (!tab.contents.isDestroyed()) tab.contents.close({ waitForBeforeUnload: false })
  }
  /** Tabs of an earlier run. None loads before it is looked at. */
  restore(urls: string[], active: number) {
    for (const url of urls) {
      const tab = new Tab(this.who)
      tab.asleep = { url, title: '' }
      this.#watch(tab)
      this.tabs.push(tab)
    }
    this.active = this.tabs[active] ?? this.tabs[0] ?? null
  }
  /** Loads a page that was asleep. False: it was not. */
  wake(tab: Tab): boolean {
    const { asleep } = tab
    if (!asleep) return false
    tab.asleep = null
    if (asleep.history) void tab.contents.navigationHistory.restore(asleep.history).catch(() => {})
    else this.go(tab, asleep.url)
    this.changed()
    return true
  }
  /** Puts the pages to sleep that nobody looked at for long (`maySleep`). */
  sleep(after: number, now = Date.now()) {
    // A window that a page opened talks to it.
    if (this.#popups.size > 0 || this.agent.doing) return
    for (const tab of [...this.tabs]) {
      // A sign-in waits on its own page: one that slept would be another.
      if (tab.asleep || tab.person || tab.contents.isDestroyed()) continue
      const shown = this.onScreen && tab === this.active
      if (shown) tab.seen = now
      const facts = { url: tab.error ? '' : tab.url, shown, playing: tab.contents.isCurrentlyAudible(), loading: tab.contents.isLoadingMainFrame(), typed: tab.typed, agent: tab.used, unseen: now - tab.seen }
      if (maySleep(facts, after)) void this.#restUnchanged(tab)
    }
  }
  async #restUnchanged(tab: Tab) {
    if (await isChanged(tab)) return void (tab.typed = true)
    // The answer took a moment: the person may be back, or the tab closed.
    if (this.tabs.includes(tab) && !tab.typed && !tab.contents.isDestroyed() && !(this.onScreen && tab === this.active)) this.#rest(tab)
  }
  /** The same tab with a view that has nothing loaded, and so no process. */
  #rest(tab: Tab) {
    const next = new Tab(this.who, undefined, tab.id)
    next.asleep = { url: tab.url, title: tab.contents.getTitle(), history: historyOf(tab) }
    next.icon = tab.icon
    this.#watch(next)
    this.tabs[this.tabs.indexOf(tab)] = next
    if (this.active === tab) this.active = next
    this.#drop(tab)
    this.#show()
    this.changed()
  }
  act(act: WebAction) {
    if (act === 'reopen') {
      const last = this.#closed.pop()
      const tab = last && this.newTab(null)
      if (tab) void tab.contents.navigationHistory.restore(last).catch(() => {})
      return
    }
    const tab = this.active
    if (tab) this.move(tab, act)
  }
  move(tab: Tab, act: Exclude<WebAction, 'reopen'>) {
    this.wake(tab)
    const { contents } = tab
    if (act === 'stop') return contents.stop()
    if (act === 'reload' && tab.failed) return this.go(tab, tab.failed)
    tab.error = null
    tab.failed = null
    if (act === 'back') contents.navigationHistory.goBack()
    else if (act === 'forward') contents.navigationHistory.goForward()
    else contents.reload()
    this.changed()
  }

  // ---- What a page may do --------------------------------------------------------------------------------------

  #watch(tab: Tab) {
    const { contents } = tab
    this.#guard(contents)
    contents.setWindowOpenHandler(({ url, disposition, postBody }) => {
      if (!mayLoad(url, true) || !this.#mayOpen()) return { action: 'deny' }
      // A window with a size of its own is a sign-in or a payment that talks to this page: it keeps its opener.
      if (disposition === 'new-window') {
        if (this.#popups.size >= MOST_POPUPS) return { action: 'deny' }
        return { action: 'allow', overrideBrowserWindowOptions: { width: 520, height: 680, parent: this.holder ?? undefined, autoHideMenuBar: true, title: siteOf(url), webPreferences: pageRules(this.who) } }
      }
      if (this.tabs.length >= MOST_TABS || postBody) return { action: 'deny' }
      return {
        action: 'allow',
        createWindow: (options) => {
          const next = this.#add(new Tab(this.who, options), disposition !== 'background-tab')
          // The agent's own click opened it: the agent may use it, where Nexus's gate allows.
          next.used = tab.used
          next.person = tab.person
          return next.contents
        },
      }
    })
    contents.on('did-create-window', (popup) => this.#popup(popup, tab.person))
    contents.on('did-start-navigation', ({ isMainFrame, isSameDocument }) => {
      if (!isMainFrame || isSameDocument) return
      tab.typed = false
      tab.logs.length = 0
      tab.icon = null
      tab.icons++
      if (tab.error) tab.error = tab.failed = null
      this.#show()
      this.changed()
    })
    contents.on('dom-ready', () => watchChanges(tab))
    contents.on('did-fail-load', (_event, code, reason, url, isMainFrame) => {
      // -3: something else took its place.
      if (!isMainFrame || code === -3) return
      tab.failed = url
      tab.error = failure(code, reason, url)
      this.#show()
      this.changed()
    })
    contents.on('render-process-gone', (_event, { reason }) => {
      if (reason === 'clean-exit') return
      tab.failed = contents.getURL()
      tab.error = 'This page stopped working.'
      this.#show()
      this.changed()
    })
    contents.on('page-favicon-updated', (_event, icons) => {
      const icon = icons.find((icon) => icon.startsWith('https://') || (icon.startsWith('data:image/') && icon.length < MOST_ICON)) ?? null
      const asked = ++tab.icons
      if (!icon?.startsWith('https://')) {
        tab.icon = icon
        return this.changed()
      }
      // The app's page loads nothing of the web, so it gets the picture itself. The website asked first.
      void picture(icon).then((found) => {
        if (tab.icons !== asked) return
        tab.icon = found && found.length < MOST_ICON ? found : null
        this.changed()
      })
    })
    for (const event of ['did-start-loading', 'did-stop-loading', 'did-navigate', 'did-navigate-in-page', 'page-title-updated'] as const) contents.on(event as 'did-stop-loading', () => this.changed())
    contents.on('console-message', ({ level, message, lineNumber, sourceId }) => {
      tab.logs.push({ level, text: message.slice(0, 4_000), line: lineNumber, source: sourceId.slice(0, 500) })
      if (tab.logs.length > 100) tab.logs.shift()
    })
    contents.on('before-input-event', (event, input) => {
      if (input.type !== 'keyDown') return
      if (this.hooks.key(this, input)) event.preventDefault()
      // The page tells of the rest (`isChanged`), but not from a frame of another site. There a paste counts too.
      else if (input.key.length === 1 && ((!input.control && !input.meta) || input.key.toLowerCase() === 'v')) tab.typed = true
    })
    contents.on('context-menu', (_event, about) => this.#menu(tab, about))
    // Later, not at once: as the app ends, the next tab's view would go into a window that is being taken apart, which
    // never finishes.
    contents.on('destroyed', () => setImmediate(() => this.close(tab)))
  }

  /** The rules of every page: a tab, and a window that one opened. */
  #guard(contents: WebContents) {
    const stay = (event: Electron.Event<Electron.WebContentsWillNavigateEventParams>) => {
      if (!mayLoad(event.url, event.isMainFrame)) event.preventDefault()
    }
    contents.on('will-navigate', stay)
    contents.on('will-frame-navigate', stay)
    contents.on('will-redirect', stay)
    // "Leave this page?" would hold a tab that the person closes.
    contents.on('will-prevent-unload', (event) => event.preventDefault())
    contents.setWebRTCIPHandlingPolicy('default_public_interface_only')
  }
  /** A page that opens window after window gets three in two seconds. */
  #mayOpen() {
    const now = Date.now()
    this.#opened = [...this.#opened.filter((at) => now - at < 2_000), now]
    return this.#opened.length <= 3
  }
  #popup(popup: BrowserWindow, person: boolean) {
    const { webContents } = popup
    this.#popups.add(popup)
    this.#guard(webContents)
    webContents.setWindowOpenHandler(({ url }) => {
      const href = webUrl(url)
      const next = href && this.#mayOpen() ? this.newTab(href) : null
      if (next) next.person = person
      return { action: 'deny' }
    })
    popup.removeMenu()
    // It has no address bar, so its title always starts with the site: a page cannot name itself as another one.
    const name = () => !popup.isDestroyed() && popup.setTitle([siteOf(webContents.getURL()), webContents.getTitle()].filter(Boolean).join(' · ').slice(0, 200))
    popup.on('page-title-updated', (event) => {
      event.preventDefault()
      name()
    })
    webContents.on('did-navigate', name)
    popup.on('closed', () => this.#popups.delete(popup))
  }
  #menu(tab: Tab, { linkURL, selectionText, isEditable, editFlags, x, y }: Electron.ContextMenuParams) {
    const { contents } = tab
    const link = webUrl(linkURL)
    const { navigationHistory } = contents
    const rows: Electron.MenuItemConstructorOptions[] = [
      ...(link
        ? [
            { label: 'Open link in new tab', click: () => void this.newTab(link) },
            { label: 'Open link in your browser', click: () => void openOutside(link) },
            { label: 'Copy link', click: () => clipboard.writeText(link) },
            { type: 'separator' as const },
          ]
        : []),
      ...(isEditable
        ? [
            { label: 'Cut', enabled: editFlags.canCut, click: () => contents.cut() },
            { label: 'Copy', enabled: editFlags.canCopy, click: () => contents.copy() },
            { label: 'Paste', enabled: editFlags.canPaste, click: () => ((tab.typed = true), contents.paste()) },
            { type: 'separator' as const },
          ]
        : selectionText.trim()
          ? [{ label: 'Copy', click: () => contents.copy() }, { type: 'separator' as const }]
          : []),
      { label: 'Back', enabled: navigationHistory.canGoBack(), click: () => this.move(tab, 'back') },
      { label: 'Forward', enabled: navigationHistory.canGoForward(), click: () => this.move(tab, 'forward') },
      { label: 'Reload', click: () => this.move(tab, 'reload') },
      { label: 'Open page in your browser', enabled: !!webUrl(tab.url), click: () => void openOutside(tab.url) },
    ]
    const at = tab.view.getBounds()
    Menu.buildFromTemplate(rows).popup({ window: this.holder ?? undefined, x: at.x + x, y: at.y + y })
  }

  // ---- Where it shows ------------------------------------------------------------------------------------------

  /** The pages move to `win`, from wherever they are. Null: nowhere, but they stay alive. */
  hold(win: BrowserWindow | null, detached = false) {
    if (this.holder === win) return
    this.#letGo()
    this.#place = null
    const before = this.holder
    if (before && !before.isDestroyed()) for (const { view } of this.tabs) before.contentView.removeChildView(view)
    this.holder = win
    this.detached = detached
    if (win) {
      const follow = () => this.#layOut()
      const gone = () => this.holder === win && this.hold(null)
      win.on('resize', follow)
      win.on('closed', gone)
      // Another page in the window: what it had placed is gone.
      const left = ({ isMainFrame, isSameDocument }: { isMainFrame: boolean; isSameDocument: boolean }) => void (isMainFrame && !isSameDocument && this.place(null))
      const { webContents } = win
      webContents.on('did-start-navigation', left)
      this.#letGo = () => {
        this.#letGo = () => {}
        if (win.isDestroyed()) return
        win.off('resize', follow)
        win.off('closed', gone)
        webContents.off('did-start-navigation', left)
      }
    }
    this.changed()
  }
  place(place: Place | null) {
    this.#place = place
    this.#show()
  }
  get onScreen() {
    return !!this.#place && !!this.holder && !this.holder.isDestroyed() && this.holder.isVisible() && !this.holder.isMinimized()
  }
  /** Only the active tab, and only while it has a page to show. */
  #show() {
    const win = this.holder
    if (!win || win.isDestroyed()) return
    const { contentView } = win
    // Looked at: a page that sleeps loads now.
    if (this.#place && this.active) {
      this.active.seen = Date.now()
      this.wake(this.active)
    }
    const shown = this.#place && this.active && this.active.url && !this.active.error ? this.active : null
    this.#layOut()
    if (shown && !contentView.children.includes(shown.view)) contentView.addChildView(shown.view)
    for (const { view } of this.tabs) if (view !== shown?.view && contentView.children.includes(view)) contentView.removeChildView(view)
  }
  #layOut() {
    if (!this.#place || !this.holder || this.holder.isDestroyed()) return
    const { rect, view, fills } = this.#place
    const [width = 0, height = 0] = this.holder.getContentSize()
    const wider = width - view.width
    const bounds = { x: rect.x + (fills ? 0 : wider), y: rect.y, width: rect.width + (fills ? wider : 0), height: rect.height + height - view.height }
    // Never over the window's own left side, whatever a page asks for.
    const x = Math.max(0, Math.round(bounds.x))
    this.active?.view.setBounds({ x, y: Math.max(0, Math.round(bounds.y)), width: Math.max(0, Math.round(bounds.x + bounds.width) - x), height: Math.max(0, Math.round(bounds.height)) })
  }

  /** A page can have no picture for a moment, such as right after it opened. */
  picture = async (tab: Tab): Promise<NativeImage> => {
    for (let tries = 1; ; tries++) {
      // A window can draw nothing and not say so. Only the first try believes it.
      const inPlace = tries === 1 && this.onScreen && tab === this.active
      const picture = await (inPlace ? take(tab) : this.#takeApart(tab)).catch((error: Error) => error.message)
      if (typeof picture !== 'string') return picture
      log('warn', `no picture of a page, try ${tries}: ${picture}`)
      if (tries === PICTURE_TRIES || tab.contents.isDestroyed()) throw new Error('The page gave no picture. Try again.')
      await wait(200)
    }
  }
  /**
   * Chromium never answers for a page in a window that was on the screen and is hidden now: such a window draws nothing
   * more. Out of a window it is the same. In one that was never shown the page draws, so it goes there for its picture.
   * A page that was hidden before it ever drew has nothing to take a picture of, so it is asked to draw first.
   */
  async #takeApart(tab: Tab): Promise<NativeImage> {
    const { width, height } = tab.view.getBounds()
    const unseen = new BaseWindow({ show: false, width, height })
    unseen.contentView.addChildView(tab.view)
    const { contents } = tab
    const rests = contents.getBackgroundThrottling()
    contents.setBackgroundThrottling(false)
    contents.invalidate()
    try {
      await wait(100)
      return await take(tab)
    } finally {
      if (!contents.isDestroyed()) contents.setBackgroundThrottling(rests)
      if (unseen.contentView.children.includes(tab.view)) unseen.contentView.removeChildView(tab.view)
      unseen.destroy()
      this.#show()
    }
  }

  /** The person signed out, or the session is gone. */
  end() {
    clearTimeout(this.#soon)
    this.#soon = undefined
    for (const popup of this.#popups) popup.destroy()
    const { holder, detached } = this
    for (const tab of this.tabs.splice(0)) this.#drop(tab)
    this.active = null
    this.hold(null)
    clearTimeout(this.#soon)
    if (detached) holder?.destroy()
  }
}

function historyOf({ contents }: Tab): Closed {
  const { navigationHistory } = contents
  return { entries: navigationHistory.getAllEntries(), index: navigationHistory.getActiveIndex() }
}

function failure(code: number, reason: string, url: string): string {
  const site = siteOf(url)
  if (code === -105 || code === -137) return `There is no website at ${site}. Check the address.`
  if (code === -102) return `${site} refused to connect. Is the server running?`
  if (code === -106) return "You're offline."
  if (code === -7 || code === -118) return `${site} took too long to answer.`
  if (code <= -200 && code > -300) return `The connection to ${site} is not secure, so the page was not opened.`
  return `${site} did not open (${reason || code}).`
}
