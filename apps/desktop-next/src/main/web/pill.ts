import { app, BrowserWindow, screen } from 'electron'
import type { PillState } from '@shared/contract'
import { sessions } from '../news'
import { goingAway } from '../quit'
import { isDev, trust } from '../security'
import { lookingAt, pagePreferences, send } from '../windows'
import type { Browser } from './browser'
import { siteOf } from './rules'

// A small window over other apps while an agent uses the Browser and the person looks elsewhere: what it does, and
// Pause, Take over and Stop at hand.

const SIZE = { width: 420, height: 48 }
let pill: BrowserWindow | undefined
let state: PillState | undefined
let place: { x: number; y: number } | undefined
let find: () => Browser | undefined = () => undefined

function make() {
  const { workArea } = screen.getDisplayNearestPoint(screen.getCursorScreenPoint())
  const at = place ?? { x: Math.round(workArea.x + (workArea.width - SIZE.width) / 2), y: workArea.y + 12 }
  const win = new BrowserWindow({
    ...SIZE,
    ...at,
    show: false,
    frame: false,
    transparent: true,
    resizable: false,
    // It never takes the keyboard away from what the person types in.
    focusable: false,
    alwaysOnTop: true,
    skipTaskbar: true,
    fullscreenable: false,
    maximizable: false,
    minimizable: false,
    title: 'Nexus is using the browser',
    type: process.platform === 'darwin' ? 'panel' : undefined,
    webPreferences: pagePreferences,
  })
  trust(win.webContents, 'pill')
  win.setAlwaysOnTop(true, 'screen-saver')
  win.setVisibleOnAllWorkspaces(true, { visibleOnFullScreen: true, skipTransformProcessType: true })
  win.on('moved', () => {
    const { x, y } = win.getBounds()
    place = { x, y }
  })
  win.on('closed', () => win === pill && (pill = undefined))
  win.webContents.on('did-finish-load', () => {
    if (state) send(win, 'app.web.pill', state)
    if (state) win.showInactive()
  })
  void win.loadURL(isDev ? new URL('/pill.html', process.env.ELECTRON_RENDERER_URL).href : 'app://nexus/pill.html')
  return win
}

/** Shows it, changes it or takes it away. */
export function redrawPill() {
  const browser = find()
  const seen = browser && (lookingAt(browser.session) || (browser.detached && browser.holder?.isFocused()))
  if (!browser || seen || goingAway()) {
    state = undefined
    pill?.destroy()
    return
  }
  state = { session: browser.session, title: sessions().find(({ id }) => id === browser.session)?.title ?? 'Nexus', site: browser.active?.url ? siteOf(browser.active.url) : '', agent: browser.agent }
  if (!pill) pill = make()
  else send(pill, 'app.web.pill', state)
}
export function startPill(working: typeof find) {
  find = working
  app.on('browser-window-focus', redrawPill)
  app.on('browser-window-blur', () => setTimeout(redrawPill, 100))
}
