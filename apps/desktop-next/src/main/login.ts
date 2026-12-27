import { app } from 'electron'
import { mkdirSync, rmSync, writeFileSync } from 'node:fs'
import { homedir } from 'node:os'
import { join } from 'node:path'
import { log } from './log'
import { onPrefs, prefs } from './prefs'

// Opens the app when the person signs in to the computer.

export const AUTOSTART = '--autostart'
const NAME = 'nexus-electron.desktop'
const folder = () => join(process.env.XDG_CONFIG_HOME || join(homedir(), '.config'), 'autostart')

/** One argument of an `Exec=` line. */
export const execArg = (text: string) => `"${text.replace(/[\\"`$]/g, '\\$&').replace(/%/g, '%%')}"`

function apply(on: boolean) {
  try {
    if (process.platform !== 'linux') {
      // The dev build is Electron itself: that must not start with the computer.
      if (app.isPackaged) app.setLoginItemSettings({ openAtLogin: on, args: [AUTOSTART] })
      return
    }
    const file = join(folder(), NAME)
    if (!on) return rmSync(file, { force: true })
    mkdirSync(folder(), { recursive: true })
    // An AppImage runs from a mount that is gone at the next start.
    const program = process.env.APPIMAGE || process.execPath
    const args = app.isPackaged ? [program, AUTOSTART] : [program, app.getAppPath(), AUTOSTART]
    writeFileSync(file, `[Desktop Entry]\nType=Application\nName=Nexus\nExec=${args.map(execArg).join(' ')}\nX-GNOME-Autostart-enabled=true\nTerminal=false\n`)
  } catch (error) {
    log('warn', `open at login: ${(error as Error).message}`)
  }
}

export function startLogin() {
  // An update can move the program.
  if (prefs().openAtLogin && process.platform === 'linux') apply(true)
  onPrefs((now, before) => now.openAtLogin !== before.openAtLogin && apply(now.openAtLogin))
}
