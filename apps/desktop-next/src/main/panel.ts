import { globalShortcut, screen, type BrowserWindow } from 'electron'
import { onPrefs, prefs, setPrefs } from './prefs'
import { redrawTray, trayBounds } from './tray'
import { mustClose, pageWindow } from './windows'

// Ask Nexus: a small window over whatever the person works in, on a shortcut that works in every app.

const USUAL = { width: 440, height: 600 }
/** It comes back with the same chat within this time. Later it starts a new one. */
const REMEMBERS = 10 * 60_000
/** A click on the tray icon first takes the focus away, and then asks for the panel. */
const JUST_NOW = 250

let panel: BrowserWindow | undefined
let hiddenAt = 0
let forget: NodeJS.Timeout | undefined
let held = 0
let error: string | null = null
let changed = () => {}

/** While a file picker is open, the panel has no focus and must stay. */
export async function holdPanel<T>(work: () => Promise<T>): Promise<T> {
  held++
  try {
    return await work()
  } finally {
    held--
    panel?.focus()
  }
}

function make(): BrowserWindow {
  const mac = process.platform === 'darwin'
  const win = pageWindow(
    'panel',
    {
      ...(prefs().panel ?? USUAL),
      minWidth: 360,
      minHeight: 320,
      frame: false,
      show: false,
      alwaysOnTop: true,
      skipTaskbar: true,
      maximizable: false,
      minimizable: false,
      fullscreenable: false,
      title: 'Ask Nexus',
      // A panel on a Mac shows over an app in full screen, and does not bring the other windows with it.
      type: mac ? 'panel' : undefined,
      vibrancy: mac ? 'popover' : undefined,
    },
    '?surface=panel',
  )
  win.setAlwaysOnTop(true, 'pop-up-menu')
  win.setVisibleOnAllWorkspaces(true, { visibleOnFullScreen: true, skipTransformProcessType: true })
  win.on('blur', () => setTimeout(() => !win.isDestroyed() && !win.isFocused() && held === 0 && !win.webContents.isDevToolsOpened() && hidePanel(), 80))
  win.on('close', (event) => {
    if (win !== panel || mustClose()) return
    event.preventDefault()
    hidePanel()
  })
  win.on('closed', () => win === panel && (panel = undefined))
  let timer: NodeJS.Timeout | undefined
  win.on('resize', () => {
    clearTimeout(timer)
    timer = setTimeout(() => {
      if (win.isDestroyed()) return
      const { width, height } = win.getBounds()
      setPrefs({ panel: { width, height } })
    }, 400)
  })
  return win
}

/** Under the tray icon where there is one, else at the top of the screen that has the pointer. */
export function placePanel({ width, height }: { width: number; height: number }, area: Electron.Rectangle, icon?: Electron.Rectangle) {
  const between = (value: number, from: number, to: number) => Math.round(Math.max(from, Math.min(value, to)))
  const tall = Math.min(height, area.height - 16)
  if (!icon?.width) return { x: Math.round(area.x + (area.width - width) / 2), y: Math.round(area.y + (area.height - tall) * 0.3), width, height: tall }
  const below = icon.y < area.y + area.height / 2
  return {
    x: between(icon.x + icon.width / 2 - width / 2, area.x + 8, area.x + area.width - width - 8),
    y: below ? Math.max(area.y, icon.y + icon.height) + 4 : area.y + area.height - tall - 8,
    width,
    height: tall,
  }
}

export function showPanel(byTray = false) {
  clearTimeout(forget)
  const fresh = !panel || panel.isDestroyed()
  const win = (panel = fresh ? make() : panel!)
  const icon = byTray && process.platform !== 'linux' ? trayBounds() : undefined
  const display = icon?.width ? screen.getDisplayMatching(icon) : screen.getDisplayNearestPoint(screen.getCursorScreenPoint())
  win.setBounds(placePanel(prefs().panel ?? USUAL, display.workArea, icon))
  const show = () => {
    win.show()
    win.focus()
    win.webContents.setBackgroundThrottling(false)
  }
  if (fresh) win.once('ready-to-show', show)
  else show()
}
export function hidePanel() {
  if (!panel || panel.isDestroyed() || !panel.isVisible()) return
  hiddenAt = Date.now()
  panel.hide()
  panel.webContents.setBackgroundThrottling(true)
  clearTimeout(forget)
  forget = setTimeout(dropPanel, REMEMBERS)
}
/** The next one starts with a new chat. */
export function dropPanel() {
  const win = panel
  panel = undefined
  if (win && !win.isDestroyed()) win.destroy()
}
export function togglePanel(byTray = false) {
  if (panel && !panel.isDestroyed() && panel.isVisible()) return hidePanel()
  if (byTray && Date.now() - hiddenAt < JUST_NOW) return
  showPanel(byTray)
}

// ---- The shortcut ----------------------------------------------------------------------------------------------

export const shortcutError = () => error

function claim(shortcut: string | null): boolean {
  globalShortcut.unregisterAll()
  if (!shortcut) return true
  try {
    return globalShortcut.register(shortcut, () => togglePanel()) && globalShortcut.isRegistered(shortcut)
  } catch {
    return false
  }
}
const TAKEN = 'Another app uses that shortcut. Try other keys.'

/** Moves the shortcut. The old one stays when the new one is taken. */
export function changeShortcut(shortcut: string | null) {
  if (claim(shortcut)) error = null
  else {
    if (!claim(prefs().shortcut)) error = TAKEN
    throw new Error(TAKEN)
  }
}
/** Off while the person presses new keys. */
export const recordShortcut = (on: boolean) => {
  if (on) globalShortcut.unregisterAll()
  else error = claim(prefs().shortcut) ? null : TAKEN
  changed()
}

export function startPanel(onChange: () => void) {
  changed = onChange
  if (!claim(prefs().shortcut)) error = 'Another app uses this shortcut. Pick other keys.'
  onPrefs((now, before) => now.shortcut !== before.shortcut && redrawTray())
}
