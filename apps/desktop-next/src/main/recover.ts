import { app, dialog, type BrowserWindow } from 'electron'
import { withDefaultInterface } from '@shared/defaultInterface'
import { enterDefaultInterface } from './defaultInterface'
import { rememberCrash } from './leftovers'
import { log } from './log'

// A page that crashes loads again, and the host process kept the session links: the person loses nothing. A page that
// crashes again at once would do so for ever, so then the person decides.

const AGAIN = 60_000

/** How a page's crash is met. */
export function nextStep(crashes: readonly number[], now: number): 'reload' | 'ask' {
  return crashes.filter((at) => now - at < AGAIN).length > 1 ? 'ask' : 'reload'
}

export function recoverPage(win: BrowserWindow, address: () => string) {
  const crashes: number[] = []
  const { webContents } = win
  let asking = false
  webContents.on('render-process-gone', (_event, { reason, exitCode }) => {
    if (reason === 'clean-exit' || win.isDestroyed()) return
    log('error', `a page stopped: ${reason} (${exitCode})`)
    if (reason !== 'killed') rememberCrash('page stopped', `${reason} (${exitCode})`, { kind: 'crash', fatal: true, name: 'PageStopped', message: `${reason} ${exitCode}`, stack: [], occurredAt: new Date().toISOString() })
    crashes.push(Date.now())
    if (nextStep(crashes, Date.now()) === 'reload') return webContents.reload()
    void ask(win, 'Nexus stopped working', 'This window crashed twice in a minute. Your sessions are safe and keep running.', ['Reopen window', 'Open an empty window', 'Open with the default interface', 'Quit Nexus']).then((choice) => {
      crashes.length = 0
      if (choice === 0) webContents.reload()
      // The view that was open may be what breaks it.
      else if (choice === 1) void webContents.loadURL(`${address().split('#')[0]}#/`)
      // Or a theme, a layout or a background: the app goes without them for this run, and nothing is deleted.
      else if (choice === 2) {
        enterDefaultInterface()
        void webContents.loadURL(withDefaultInterface(address()))
      }
      else app.quit()
    })
  })
  win.on('responsive', () => log('info', 'a page answers again'))
  win.on('unresponsive', () => {
    log('warn', "a page isn't answering")
    if (asking) return
    asking = true
    void ask(win, "Nexus isn't answering", "You can wait or reload this window. If you reload, text you haven't sent may be lost.", ['Wait', 'Reload']).then((choice) => {
      asking = false
      if (choice === 1 && !win.isDestroyed()) webContents.forcefullyCrashRenderer()
    })
  })
}

async function ask(win: BrowserWindow, message: string, detail: string, buttons: string[]): Promise<number> {
  const options = { type: 'warning', message, detail, buttons, defaultId: 0, cancelId: 0, noLink: true } satisfies Electron.MessageBoxOptions
  const { response } = await (win.isVisible() ? dialog.showMessageBox(win, options) : dialog.showMessageBox(options))
  return response
}
