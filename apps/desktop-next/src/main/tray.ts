import { app, Menu, nativeImage, nativeTheme, Tray, type MenuItemConstructorOptions } from 'electron'
import { execFile } from 'node:child_process'
import { promisify } from 'node:util'
import { type BotsNews, botsWaiting } from '@shared/botNews'
import type { SessionNews } from '@shared/news'
import { botNews, onBots } from './botNews'
import light from './assets/tray.png?asset'
import small from './assets/trayTemplate.png?asset'
import large from './assets/trayTemplate@2x.png?asset'
import { log } from './log'
import { onNews, person, sessions } from './news'
import { onPrefs, prefs } from './prefs'

// The tray icon and its menu. Closing the last window keeps the app only while the icon is there: without it the
// person could not come back.

export interface TrayActions {
  panel(): void
  open(): void
  newWindow(): void
  command(id: string): void
  path(path: string): void
  update(): void
  quit(): void
}

const run = promisify(execFile)
/** On Linux a tray needs a desktop that draws one. GNOME has none without an extension. */
async function deskHasTray(): Promise<boolean> {
  if (process.platform !== 'linux') return true
  if (!app.isPackaged && process.env.NEXUS_ELECTRON_TRAY) return process.env.NEXUS_ELECTRON_TRAY === '1'
  const [to, path, get, face, property] = ['org.kde.StatusNotifierWatcher', '/StatusNotifierWatcher', 'org.freedesktop.DBus.Properties.Get', 'org.kde.StatusNotifierWatcher', 'IsStatusNotifierHostRegistered'] as const
  const ways: [string, string[]][] = [
    ['gdbus', ['call', '--session', '--dest', to, '--object-path', path, '--method', get, face, property]],
    ['dbus-send', ['--session', '--print-reply', `--dest=${to}`, path, get, `string:${face}`, `string:${property}`]],
  ]
  for (const [program, args] of ways) {
    try {
      return /true/.test((await run(program, args, { timeout: 2_000 })).stdout)
    } catch (error) {
      // The program is not there: try the other one. It ran and was refused: there is no tray.
      if ((error as NodeJS.ErrnoException).code !== 'ENOENT') return false
    }
  }
  return false
}

const cut = (text: string) => ([...text].length > 48 ? `${[...text].slice(0, 47).join('')}…` : text)
// `&` marks a key in a menu.
const label = (text: string) => cut(text.replace(/\s+/g, ' ')).replace(/&/g, '&&')

/** The menu's rows. */
export function trayRows(state: { signedIn: boolean; sessions: readonly SessionNews[]; bots?: BotsNews; shortcut: string | null; updateReady: boolean }, act: TrayActions): MenuItemConstructorOptions[] {
  const recent = state.sessions.filter(({ child, archived }) => !child && !archived).sort((a, b) => b.actedAt - a.actedAt).slice(0, 5)
  const waiting = recent.filter((one) => one.waiting > 0).length
  // Only the bots that wait: the others are in the app.
  const bots = state.bots ? botsWaiting(state.bots).slice(0, 5) : []
  return [
    { label: 'Ask Nexus', accelerator: state.shortcut ?? undefined, registerAccelerator: false, click: act.panel },
    state.signedIn ? { label: 'New Session', click: () => act.command('session.new') } : { label: 'Sign In…', click: act.open },
    { type: 'separator' },
    ...(state.signedIn
      ? [
          {
            label: waiting > 0 ? `Recent (${waiting} ${waiting === 1 ? 'needs' : 'need'} input)` : 'Recent',
            enabled: recent.length > 0,
            submenu: recent.map((one) => ({ label: `${label(one.title)}${one.waiting > 0 ? '  ·  Needs input' : one.busy ? '  ·  Working' : ''}`, click: () => act.path(`/session/${encodeURIComponent(one.id)}`) })),
          },
          ...(bots.length > 0
            ? [
                {
                  label: `Bots (${bots.length} ${bots.length === 1 ? 'needs' : 'need'} input)`,
                  submenu: bots.map((one) => ({ label: `${label(one.name)}  ·  Needs input`, click: () => act.path(`/bot/${encodeURIComponent(one.id)}`) })),
                },
              ]
            : []),
        ]
      : []),
    { type: 'separator' },
    { label: 'Open Nexus', click: act.open },
    { label: 'New Window', click: act.newWindow },
    { label: 'Settings…', click: () => act.path('/settings?section=computer') },
    { label: 'Send Feedback…', click: () => act.command('feedback.open') },
    { label: state.updateReady ? 'Restart to Update' : 'Check for Updates…', click: act.update },
    { type: 'separator' },
    { label: 'Quit Nexus', click: act.quit },
  ]
}

let tray: Tray | null = null
let refresh = () => {}
export const hasTray = () => tray !== null
export const trayBounds = () => tray?.getBounds()
/** The menu shows something that changed. */
export const redrawTray = () => refresh()

function icon() {
  if (process.platform !== 'darwin') return nativeImage.createFromPath(light)
  const image = nativeImage.createFromPath(small)
  image.addRepresentation({ scaleFactor: 2, buffer: nativeImage.createFromPath(large).toPNG() })
  image.setTemplateImage(true)
  return image
}

export async function startTray(act: TrayActions, updateReady: () => boolean) {
  if (!(await deskHasTray())) return log('info', 'this desktop shows no tray: closing the last window quits')
  tray = new Tray(icon())
  tray.setToolTip('Nexus')
  let shown = ''
  refresh = () => {
    const state = { signedIn: person() !== null, sessions: sessions(), bots: botNews(), shortcut: prefs().shortcut, updateReady: updateReady() }
    const rows = trayRows(state, act)
    // An open menu closes when it is set again: only when its words change.
    const words = JSON.stringify(rows)
    if (words === shown) return
    shown = words
    const menu = Menu.buildFromTemplate(rows)
    if (process.platform === 'linux') tray?.setContextMenu(menu)
    else current = menu
  }
  let current: Menu | undefined
  // A click opens Ask Nexus, the other button the menu. Linux tells of no clicks: there both show the menu.
  if (process.platform !== 'linux') {
    tray.on('click', act.panel)
    tray.on('right-click', () => tray?.popUpContextMenu(current))
  }
  refresh()
  onNews(refresh)
  onBots(refresh)
  onPrefs(refresh)
  nativeTheme.on('updated', () => tray?.setImage(icon()))
}
