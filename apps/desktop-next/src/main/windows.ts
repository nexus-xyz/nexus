import { app, BrowserWindow, dialog, nativeTheme, type WebContents } from 'electron'
import { release } from 'node:os'
import { join } from 'node:path'
import type { AppEventName, AppEvents, OpenRequest } from '@shared/contract'
import { canBlur } from '@shared/blur'
import { MAX_WAITING } from '@shared/links'
import { barHeight, lightsAt } from '@shared/titleBar'
import { contextMenu } from './context-menu'
import { addressFor, enterDefaultInterface } from './defaultInterface'
import { log } from './log'
import { recoverPage } from './recover'
import { isTrusted, pageUrl, surfaceFor, trust, type Surface } from './security'
import { whileAsking } from './stoodStill'
import { SMALLEST, windowState } from './window-state'

// The app's windows. What a notification, the tray or a link asks for goes to the window that was in front last.

interface Entry {
  win: BrowserWindow
  /** The page draws and listens. */
  ready: boolean
  waiting: OpenRequest[]
  /** The session on its screen. */
  session: string | null
  /** Files with unsaved text, and whether this computer keeps it. */
  unsaved: number
  kept: boolean
  /** Its close is cleared: what had to be asked is answered, and the page has saved. */
  leaving: boolean
  /** The page has a note that is not on disk yet. */
  unwritten: boolean
  /** Its page is saving before it closes; then it may close. */
  closing: boolean
}
/** The one in front last comes first. The Ask Nexus panel and a Browser window are not here. */
let order: Entry[] = []
let live = { staysOpen: () => false, connect: (_win: BrowserWindow) => {}, gone: (_id: number) => {} }

/** `staysOpen`: the app goes on without a window. `connect`: gives a page that asks its link to the host process. */
export function startWindows(options: typeof live) {
  live = options
  // The system turned dark or light while the app is open, and the app follows it.
  nativeTheme.on('updated', titleBarSymbols)
}

export const appWindows = () => order.map(({ win }) => win)
/** Every window that shows the app's page, the panel too. */
export const pageWindows = () => BrowserWindow.getAllWindows().filter(({ webContents }) => isTrusted(webContents))
export const frontWindow = () => order[0]?.win
const entryOf = (contents: WebContents) => order.find(({ win }) => win.webContents === contents)

/** What a window of the app's own page starts with. */
export const pagePreferences = {
  preload: join(__dirname, '../preload/index.cjs'),
  sandbox: true,
  contextIsolation: true,
  nodeIntegration: false,
  webSecurity: true,
  webviewTag: false,
  navigateOnDragDrop: false,
  spellcheck: true,
  v8CacheOptions: 'bypassHeatCheck',
  backgroundThrottling: false,
} satisfies Electron.WebPreferences

const mac = process.platform === 'darwin'
const canGlass = canBlur(process.platform, release())
/** The page says so before its window shows (`app.setGlass`): the person's choice is the page's to keep. */
let glass = canGlass
const CLEAR = '#00000000'
const background = () => (glass ? CLEAR : solid())
/** The blur behind the page. On a Mac it stays when another app is in front, as the page's own tint does. */
const MATERIAL = { vibrancy: 'under-window', visualEffectState: 'active' } as const

/** Shows the desktop through every window of the app, or not. */
export function setGlass(through: boolean) {
  if (!canGlass || through === glass) return
  glass = through
  for (const win of appWindows()) {
    if (win.isDestroyed()) continue
    if (mac) win.setVibrancy(glass ? MATERIAL.vibrancy : null)
    else win.setBackgroundMaterial(glass ? 'acrylic' : 'none')
    win.setBackgroundColor(background())
  }
}
const solid = () => (nativeTheme.shouldUseDarkColors ? '#09090a' : '#f4f4f6')
const symbols = () => (nativeTheme.shouldUseDarkColors ? '#e8e8e8' : '#1a1a1a')

/** Window control colours follow the theme on Windows and Linux, where the title bar is an overlay. */
export function titleBarSymbols() {
  if (mac) return
  for (const win of appWindows()) if (!win.isDestroyed()) win.setTitleBarOverlay({ color: '#00000000', symbolColor: symbols() })
}

/** On a Mac a full-screen window that hides leaves an empty screen behind, so it comes out of that first. */
export function hideWindow(win: BrowserWindow) {
  if (!win.isFullScreen()) return win.hide()
  win.once('leave-full-screen', () => win.hide())
  win.setFullScreen(false)
}

/** A window that shows the app's page, in `surface`'s form. */
export function pageWindow(surface: Surface, options: Electron.BrowserWindowConstructorOptions, search = ''): BrowserWindow {
  const win = new BrowserWindow({ show: false, title: 'Nexus', backgroundColor: solid(), ...options, webPreferences: pagePreferences })
  const { id, webContents } = win
  trust(webContents, surface)
  // Its preload asks before the page's own code runs. After the load would be late: the first draw waits for the host.
  webContents.ipc.on('host-port', () => live.connect(win))
  recoverPage(win, () => pageUrl(search))
  contextMenu(win)
  // A page that no one can see counts as hidden: it draws nothing, asks for nothing by the clock, and nothing in it is
  // "seen". One behind another window goes on.
  const hide = () => webContents.setBackgroundThrottling(true)
  const show = () => webContents.setBackgroundThrottling(false)
  win.on('hide', hide)
  win.on('minimize', hide)
  win.on('show', show)
  win.on('restore', show)
  win.on('closed', () => live.gone(id))
  void win.loadURL(addressFor(pageUrl(search))).catch((error: Error) => log('error', `a page didn't load: ${error.message}`))
  return win
}

/** `address`: the view it opens on, as in the page's own links. `plain`: the default interface from now on in this run (./defaultInterface.ts). */
export function newWindow({ address, hidden = false, plain = false }: { address?: string; hidden?: boolean; plain?: boolean } = {}): BrowserWindow {
  if (plain) enterDefaultInterface()
  const { bounds, maximized } = windowState.load()
  const front = frontWindow()
  // A second window does not hide the first one.
  const place = front && !front.isDestroyed() && bounds.x !== undefined ? { ...bounds, x: front.getNormalBounds().x + 28, y: front.getNormalBounds().y + 28 } : bounds
  const win = pageWindow(
    'app',
    {
      ...place,
      minWidth: SMALLEST.width,
      minHeight: SMALLEST.height,
      titleBarStyle: mac ? 'hiddenInset' : 'hidden',
      // In the middle of the page's title bar of 36 px (app/Shell.tsx).
      trafficLightPosition: mac ? lightsAt(1) : undefined,
      titleBarOverlay: mac ? undefined : { color: '#00000000', symbolColor: symbols(), height: barHeight(1) },
      backgroundColor: background(),
      ...(mac && glass ? MATERIAL : {}),
      ...(!mac && glass ? { backgroundMaterial: 'acrylic' as const } : {}),
    },
    address ? `#${address}` : '',
  )
  // The page's bar grows and shrinks with its zoom, and the system's buttons stay in the middle of it.
  win.webContents.ipc.on('zoom', (_event, zoom: unknown) => {
    if (win.isDestroyed() || typeof zoom !== 'number' || !(zoom >= 0.5 && zoom <= 2)) return
    if (mac) win.setWindowButtonPosition(lightsAt(zoom))
    else win.setTitleBarOverlay({ color: '#00000000', symbolColor: symbols(), height: barHeight(zoom) })
  })
  const entry: Entry = { win, ready: false, waiting: [], session: null, unsaved: 0, kept: true, leaving: false, unwritten: false, closing: false }
  order = [entry, ...order]
  if (maximized && !front && !hidden) win.maximize()
  windowState.track(win)

  // Show only once the first frame with real content is painted: no white flash, no layout jump.
  if (!hidden) win.once('ready-to-show', () => win.show())
  win.webContents.on('did-start-navigation', ({ isMainFrame, isSameDocument }) => {
    if (isMainFrame && !isSameDocument) Object.assign(entry, { ready: false, unsaved: 0, leaving: false, unwritten: false })
  })
  win.on('focus', () => (order = [entry, ...order.filter((one) => one !== entry)]))
  win.on('close', (event) => {
    if (quitting) return
    // The last one only hides: it is there again at once, with everything as it was.
    if (order.length > 1 || !live.staysOpen()) {
      if (entry.leaving) return
      event.preventDefault()
      // A second click while it saves starts nothing.
      if (entry.closing) return
      entry.closing = true
      void mayClose(entry)
        .then((yes) => {
          if (!yes || win.isDestroyed()) return
          entry.leaving = true
          win.close()
        })
        .finally(() => (entry.closing = false))
      return
    }
    event.preventDefault()
    // A close that was cleared while another window was still there ends here: the next one asks and saves again.
    entry.leaving = false
    hideWindow(win)
  })
  // The page holds text that a reload or a close would lose.
  win.webContents.on('will-prevent-unload', (event) => {
    if (quitting || entry.leaving || whileAsking(() => dialog.showMessageBoxSync(win, unsavedQuestion(Math.max(entry.unsaved, 1), false))) === 0) event.preventDefault()
  })
  if (hidden) win.webContents.setBackgroundThrottling(true)
  win.on('closed', () => (order = order.filter((one) => one !== entry)))
  return win
}

export function unsavedQuestion(count: number, kept: boolean, verb: 'Close' | 'Quit' | 'Restart' = 'Close'): Electron.MessageBoxSyncOptions {
  return {
    type: 'warning',
    message: count === 1 ? 'A file has unsaved changes' : `${count} files have unsaved changes`,
    detail: kept ? "Your changes are kept on this computer. You'll see them when you open Files again." : "Your changes will be lost. Your organization doesn't allow saving on this computer, or saving failed.",
    buttons: [kept ? `${verb} anyway` : `Discard and ${verb.toLowerCase()}`, 'Cancel'],
    defaultId: 1,
    cancelId: 1,
    noLink: true,
  }
}
async function mayDiscard(win: BrowserWindow, count: number, kept: boolean): Promise<boolean> {
  // A quit can close the window while it saves. There is nothing left to ask about.
  if (win.isDestroyed()) return false
  return (await dialog.showMessageBox(win, unsavedQuestion(count, kept))).response === 0
}

/** The files with unsaved text first, as the person may still say no; then what the page has not written yet. */
async function mayClose(entry: Entry): Promise<boolean> {
  const asked = entry.unsaved
  if (asked && !(await mayDiscard(entry.win, asked, entry.kept))) return false
  const failed = await savePage(entry)
  if (failed && !(await mayDiscard(entry.win, failed, false))) return false
  // Text typed while the page saved was not asked about, and `leaving` would let it go.
  return asked > 0 || !entry.unsaved || mayDiscard(entry.win, entry.unsaved, entry.kept)
}

/** How long a page gets to save: with a note that waits, and with none that main knows of. */
const SAVE_IN = 5_000
const LOOK_IN = 1_000
let asks = 0
const saving = new Map<number, { contents: WebContents; done: (failed: number) => void }>()
export function waits(contents: WebContents, yes: boolean) {
  const entry = entryOf(contents)
  if (entry) entry.unwritten = yes
}
export function saved(contents: WebContents, id: number, failed: number) {
  const asked = saving.get(id)
  if (asked?.contents === contents && Number.isSafeInteger(failed) && failed >= 0) asked.done(failed)
}
/** Asks one page to save what waits. Answers how many files are not saved. */
function savePage(entry: Entry): Promise<number> {
  const { win } = entry
  if (!entry.ready || win.isDestroyed()) return Promise.resolve(0)
  const id = ++asks
  return new Promise((resolve) => {
    const done = (failed: number) => {
      clearTimeout(timer)
      saving.delete(id)
      resolve(failed)
    }
    const giveUp = () => {
      // A page that hangs with nothing waiting has nothing to ask the person about.
      if (!entry.unwritten) log('warn', 'a page did not answer the request to save; nothing of it was waiting')
      done(entry.unwritten ? 1 : 0)
    }
    const first = entry.unwritten ? SAVE_IN : LOOK_IN
    let timer = setTimeout(() => {
      // The page can say that a note waits just after it was asked. It gets the rest of the full time.
      if (first === LOOK_IN && entry.unwritten) timer = setTimeout(giveUp, SAVE_IN - LOOK_IN)
      else giveUp()
    }, first)
    saving.set(id, { contents: win.webContents, done })
    send(win, 'app.desktop.saving', { id })
  })
}
/** Every window's page, before the app goes. */
export const savePages = async () => (await Promise.all(order.map(savePage))).reduce((sum, failed) => sum + failed, 0)

export function unsaved(contents: WebContents, count: number, kept: boolean) {
  const entry = entryOf(contents)
  if (entry) Object.assign(entry, { unsaved: count, kept })
}
/** How long a page gets to hold its messages. Its own wait for them is shorter. */
const HOLD_IN = 2_000
const holding = new Map<WebContents, () => void>()
export const held = (contents: WebContents) => holding.get(contents)?.()
/** Before this computer's agents are stopped: no page sends them a message after it. */
export async function holdMessages() {
  await Promise.all(
    order.filter(({ ready, win }) => ready && !win.isDestroyed()).map(({ win }) => new Promise<void>((resolve) => {
      holding.set(win.webContents, resolve)
      setTimeout(resolve, HOLD_IN)
      send(win, 'app.desktop.stopping', undefined)
    })),
  )
  holding.clear()
}

/** Over all windows. */
export const unsavedNow = () => ({ count: order.reduce((sum, one) => sum + one.unsaved, 0), kept: order.every((one) => !one.unsaved || one.kept) })

let quitting = false
/** From here on a window that closes is gone. */
export const letWindowsClose = (yes = true) => (quitting = yes)
/** A window that only hides when it is closed must close now: one that refuses cancels the whole quit. */
export const mustClose = () => quitting

export function bringForward(win: BrowserWindow) {
  if (win.isMinimized()) win.restore()
  win.show()
  win.focus()
  if (mac) app.focus({ steal: true })
}
/** The front window, or a new one. */
export function showApp(): BrowserWindow {
  const win = frontWindow() ?? newWindow()
  bringForward(win)
  return win
}

/** Brings the app forward and has the page do `request`, now or once it draws. */
export function ask(request: OpenRequest) {
  const session = request.kind === 'path' ? /^\/session\/([^/?]+)$/.exec(request.path)?.[1] : undefined
  const showing = session && order.find((entry) => entry.session === decodeURIComponent(session))
  const entry = showing || order[0] || (newWindow(), order[0]!)
  bringForward(entry.win)
  if (entry.ready) send(entry.win, 'app.desktop.open', request)
  else if (entry.waiting.length < MAX_WAITING) entry.waiting.push(request)
}
/** The same without bringing it forward. A window that is not there yet has nobody to tell. */
export function tellFront(request: OpenRequest) {
  const front = order[0]
  if (front?.ready) send(front.win, 'app.desktop.open', request)
}
export function pageReady(contents: WebContents): OpenRequest[] {
  const entry = entryOf(contents)
  if (!entry) return []
  entry.ready = true
  return entry.waiting.splice(0)
}
/** What the Ask Nexus panel shows. It is not in the order, and what it shows is on screen too. */
const panel: { win?: BrowserWindow | null; session: string | null } = { session: null }
export function showing(contents: WebContents, session: string | null) {
  const entry = entryOf(contents)
  if (entry) entry.session = session
  else if (surfaceFor(contents) === 'panel') Object.assign(panel, { win: BrowserWindow.fromWebContents(contents), session })
}
/** Whether the person looks at `session` now. */
export const lookingAt = (session: string) => [...order, panel].some(({ win, session: shown }) => shown === session && !!win && !win.isDestroyed() && win.isVisible() && !win.isMinimized() && win.isFocused())

/** A typed push from main to one window (`window.nexus.on('app.*', ...)`). */
export function send<E extends AppEventName>(win: BrowserWindow | null | undefined, event: E, payload: AppEvents[E]) {
  if (win && !win.isDestroyed()) win.webContents.send('app:event', event, payload)
}
/** To every page of the app, the panel's too. */
export function sendAll<E extends AppEventName>(event: E, payload: AppEvents[E]) {
  for (const win of pageWindows()) send(win, event, payload)
}
