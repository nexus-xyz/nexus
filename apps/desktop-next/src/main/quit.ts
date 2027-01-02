import { app, BrowserWindow, dialog, powerMonitor } from 'electron'
import { stopHost } from './host'
import { log } from './log'
import { countAtWork, stopAgents } from './news'
import { prefs } from './prefs'
import { surfaceFor } from './security'
import { frontWindow, hideWindow, holdMessages, letWindowsClose, savePages, unsavedNow, unsavedQuestion } from './windows'

// The engine is a program of its own: it and its agents outlive the app. So quitting asks what should happen with
// agents that work, unless the person chose once in the settings.

let agreed = false
let asking = false
/** Runs when everything else is done, in place of the usual end: the installer of an update. */
let last: ((stopped: boolean) => void) | undefined
/** The person chose to stop the agents that worked. */
let stopped = false

/** How long the windows get to close by themselves, and then how long their pages get to write what was typed. */
const CLOSE_IN = 5_000
const WRITE_IN = 1_000
let limit: NodeJS.Timeout | undefined

export type Choice = 'keep' | 'stop' | 'cancel'

/** This computer's agents at work. `sure`: the engine said so just now. If not, it is the last that the app knew. */
type AtWork = { count: number; sure: boolean }

/** Whether to end now, and what the agents do. Without an answer of the engine nobody knows that none works: the person is asked. */
export async function mayQuit(atWork: () => Promise<AtWork>, keepAgents: boolean, ask: (count: number) => Promise<Choice>): Promise<Choice> {
  if (keepAgents) return 'keep'
  const { count, sure } = await atWork()
  const choice = count === 0 && sure ? 'keep' : await ask(count)
  log('info', `quit: ${count} agents at work (${sure ? 'the engine says' : 'the engine did not answer, last known'}), ${count === 0 && sure ? 'not asked' : `asked: ${choice}`}`)
  return choice
}

/** `count` 0: agents may work, and the app doesn't know of any. */
export function quitQuestion(count: number, restarting: boolean) {
  const one = count === 1
  return {
    type: 'question',
    message: !count ? 'Agents may still be working' : restarting ? `Restart with ${count} ${one ? 'agent' : 'agents'} running?` : `${one ? 'An agent is' : `${count} agents are`} still working`,
    detail: `${count ? '' : "Nexus couldn't check. "}${one ? 'It' : 'They'} can continue in the background${restarting ? ' while Nexus restarts' : ''}, and ${one ? 'its session shows' : 'their sessions show'} the result when you open Nexus again.`,
    buttons: [`${restarting ? 'Restart' : 'Quit'}, let ${one ? 'it' : 'them'} finish`, restarting ? (one ? 'Stop it and restart' : 'Stop them and restart') : one ? 'Stop it and quit' : 'Stop them and quit', 'Cancel'],
    defaultId: 0,
    cancelId: 2,
    noLink: true,
  } satisfies Electron.MessageBoxOptions
}

async function box(options: Electron.MessageBoxOptions): Promise<number> {
  const win = frontWindow()
  // On a minimized window nobody would see the question, and the quit would wait for its answer.
  if (win?.isMinimized()) win.restore()
  return (await (win?.isVisible() ? dialog.showMessageBox(win, options) : dialog.showMessageBox(options))).response
}
async function ask(count: number, restarting: boolean): Promise<Choice> {
  const response = await box(quitQuestion(count, restarting))
  return (['keep', 'stop', 'cancel'] as const)[response] ?? 'cancel'
}

/** The app is on its way out: what closes now was not closed by the person. */
export const quitting = () => agreed

/** The windows go at once, as the person asked, and the stop goes on behind them. It ends the app also when it fails. Their pages live on, and write what was typed when they close. */
export async function stopBehind(windows: readonly BrowserWindow[], stop: () => Promise<void>) {
  try {
    for (const win of windows) if (!win.isDestroyed() && win.isVisible()) hideWindow(win)
    await stop()
  } catch (error) {
    log('error', `quit: the agents were not stopped: ${(error as Error).message}`)
  }
}

/** The one way out. `then` runs in place of the usual end, and hears whether the agents were stopped. Answers false when the person stays. */
export async function quit(then?: (stopped: boolean) => void): Promise<boolean> {
  if (asking) return false
  asking = true
  try {
    const { count, kept } = unsavedNow()
    if (count) {
      if ((await box(unsavedQuestion(count, kept, then ? 'Restart' : 'Quit'))) !== 0) return false
    }
    const choice = await mayQuit(countAtWork, prefs().keepAgents, (count) => ask(count, !!then))
    if (choice === 'cancel') return false
    // Only now: the person could still make a note while the question above was open.
    const failed = await savePages()
    if (failed && (await box(unsavedQuestion(failed, false, then ? 'Restart' : 'Quit'))) !== 0) return false
    stopped = choice === 'stop'
    if (stopped) await stopBehind(BrowserWindow.getAllWindows(), () => holdMessages().then(stopAgents))
  } finally {
    asking = false
  }
  agreed = true
  last = then
  app.quit()
  return true
}

/** The last resort, for a window that does not close: a page that hangs, or one that refuses. The rest of the way out is the usual one. */
async function closeLate() {
  const late = BrowserWindow.getAllWindows()
  log('warn', `quit: not closed after ${CLOSE_IN} ms: ${late.map(({ webContents }) => surfaceFor(webContents) ?? 'website').join(', ') || 'no window'}`)
  // A window that is destroyed tells its page nothing, and the page writes the last words on `pagehide`.
  const written = late.map(({ webContents }) => surfaceFor(webContents) && webContents.executeJavaScript(`void dispatchEvent(new Event('pagehide'))`).catch(() => {}))
  await Promise.race([Promise.all(written), new Promise((resolve) => setTimeout(resolve, WRITE_IN))])
  for (const win of late) if (!win.isDestroyed()) win.destroy()
  app.quit()
}

export function startQuit() {
  // The computer shuts down: a question would only be in the way.
  // The pages are asked to save, and nothing waits for them.
  const now = () => ((agreed = true), void savePages())
  powerMonitor.on('shutdown', now)
  app.on('browser-window-created', (_event, win) => process.platform === 'win32' && win.on('session-end', now))
  app.on('before-quit', (event) => {
    if (!agreed) {
      event.preventDefault()
      void quit().catch((error: Error) => log('error', `quit: ${error.message}`))
      return
    }
    letWindowsClose()
    limit ??= setTimeout(() => void closeLate(), CLOSE_IN)
  })
  app.on('will-quit', (event) => {
    clearTimeout(limit)
    stopHost()
    if (!last) return
    event.preventDefault()
    const run = last
    last = undefined
    run(stopped)
  })
}
