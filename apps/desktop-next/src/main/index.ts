import { app, Menu, powerMonitor } from 'electron'
import { join } from 'node:path'
import { DEFAULT_INTERFACE_ARG } from '@shared/defaultInterface'
import { errorSeen } from '@shared/errorReport'
import { guardDnsHints } from './artifactNet'
import { startAwake } from './awake'
import { takeEarlierPrefs } from './earlier'
import { noteError } from './errors'
import { connect, startHost, tell } from './host'
import { registerAppHandlers, tellState } from './ipc'
import { flushLog, keepLog, log } from './log'
import { linksIn, openLinks } from './links'
import { AUTOSTART, startLogin } from './login'
import { buildMenu } from './menu'
import { agentsStopped, atWorkSaid, setPerson, takeNews } from './news'
import { takeBots } from './botNews'
import { namesOf } from './names'
import { dropNotices, startNotify } from './notify'
import { dropPanel, startPanel, togglePanel } from './panel'
import { policy } from './policy'
import { prefs } from './prefs'
import { quit, startQuit } from './quit'
import { recordNow, recordStart, recordThisStart, stopRecording } from './recording'
import { claimScheme, guardContents, hardenSession, readPageEarly, serveRenderer } from './security'
import { startStoodStill } from './stoodStill'
import { hasTray, redrawTray, startTray, type TrayActions } from './tray'
import { expectAgents, rememberCrash } from './leftovers'
import { checkForUpdates, replaces, restartToUpdate, signed, startUpdates, updateState } from './updates'
import { endBrowsers, endTool, runTool, startBrowsers } from './web'
import { appWindows, ask, frontWindow, newWindow, pageWindows, sendAll, showApp, startWindows } from './windows'

// Starts the app. Each part of it lives in its own file; this only puts them together.

const NAMES = namesOf({ signed: signed(), replaces: !!replaces() })
// Its own id beside the older Nexus app. In its place it has that app's, so that a pinned button stays one with its window.
app.setAppUserModelId(replaces() ? 'xyz.nexus.desktop-gpui' : 'xyz.nexus.desktop-electron')
app.setPath('userData', join(app.getPath('appData'), NAMES.folder))
// Chromium takes the name of now for its item in a Mac's Keychain. What a person reads comes when the app is ready.
app.setName(process.platform === 'darwin' ? NAMES.key : NAMES.shown)
// Windows starts it in its own folder, and moves no folder that a program works in. The engine and an editor that it
// starts live on, so they must not work there: an update could not take the folder's place.
if (process.platform === 'win32' && app.isPackaged) process.chdir(app.getPath('home'))
// Seen, not handled: what happens on a crash stays as it was.
process.on('uncaughtExceptionMonitor', (error) => {
  rememberCrash(error.name, error.message, errorSeen(error, { folder: __dirname, fatal: true, kind: 'crash' }))
  flushLog()
})
process.on('unhandledRejection', (error) => {
  log('error', `unhandled: ${error instanceof Error ? (error.stack ?? error.message) : String(error)}`)
  noteError(errorSeen(error, { folder: __dirname }))
})
app.on('quit', flushLog)
// Dev and screenshot runs keep their window prefs and storage apart from a real install. Must run before the
// single-instance lock, which is per userData folder.
if (process.env.NEXUS_ELECTRON_USER_DATA) app.setPath('userData', process.env.NEXUS_ELECTRON_USER_DATA)

// Electron renders through Chromium's GPU compositor already; these flags keep scrolling and animation on the
// fast path on Linux too, and opt into the modern platform features we rely on.
app.commandLine.appendSwitch('enable-features', 'CanvasOopRasterization,UseSkiaRenderer,WaylandWindowDecorations,GlobalShortcutsPortal')
app.commandLine.appendSwitch('ozone-platform-hint', 'auto')
guardDnsHints()

claimScheme()
if (app.requestSingleInstanceLock()) start()
// The first copy has what this one was started with (`second-instance`).
else app.exit(0)

function start() {
  const early: string[] = []
  readPageEarly()
  keepLog(join(app.getPath('userData'), 'logs'))
  log('info', `started ${app.getVersion()} on ${process.platform}`)
  void policy()
  if (replaces()) {
    takeEarlierPrefs()
    expectAgents()
  }
  guardContents()
  startQuit()

  // A Mac gives links in this way, also before the app is ready.
  app.on('open-url', (event, link) => {
    event.preventDefault()
    if (app.isReady()) openLinks(linksIn([link]))
    else early.push(link)
  })
  app.on('second-instance', (_event, args) => {
    const links = linksIn(args)
    if (links.length > 0) openLinks(links)
    else if (args.includes('--new-window') || args.includes(DEFAULT_INTERFACE_ARG)) newWindow({ plain: args.includes(DEFAULT_INTERFACE_ARG) })
    else if (!args.includes(AUTOSTART)) showApp()
  })
  // Without a tray, nothing would bring a closed app back.
  app.on('window-all-closed', () => process.platform !== 'darwin' && !hasTray() && app.quit())

  void app.whenReady().then(async () => {
    app.setName(NAMES.shown)
    startStoodStill()
    serveRenderer()
    void hardenSession().catch((error: unknown) => log('error', `could not limit the window's connections: ${String(error)}`))
    startWindows({ staysOpen: () => hasTray() || process.platform === 'darwin', connect, gone: (windowId) => tell({ kind: 'detach', windowId }) })
    const quiet = process.argv.includes(AUTOSTART) || prefs().startHidden
    const links = linksIn([...early, ...process.argv.slice(1)])
    // First of all: the page waits for its answer.
    startHost({
      windows: pageWindows,
      hear(message) {
        if (message.kind === 'news') takeNews(message.news)
        else if (message.kind === 'bots') takeBots(message.news)
        else if (message.kind === 'agents-stopped') agentsStopped()
        else if (message.kind === 'at-work') atWorkSaid(message.count)
        else if (message.kind === 'tool') runTool(message)
        else if (message.kind === 'tool-over') endTool(message.id)
        else if (message.kind === 'account') {
          // Another person: their websites close first, while they still are this person's. The same person in another
          // organization keeps them: their agents still work there (./web/browser.ts keeps each one's own store).
          if (!message.moved) endBrowsers()
          setPerson(message.scope)
          // Another person's chat must not wait in the panel. Nexus's conversation is one for each organization.
          dropPanel()
          if (!message.moved) dropNotices()
          redrawTray()
          // They confirmed it in their browser: back to the app.
          if (message.fresh) showApp()
        }
      },
    })
    // Then the window: its page loads in a process of its own while the rest starts here. What it asks of this one waits
    // until all of this ran.
    const plain = process.argv.includes(DEFAULT_INTERFACE_ARG)
    const first = quiet && links.length === 0 && !plain ? undefined : newWindow({ plain })
    if (first) recordThisStart(first.webContents)
    // A connection from before the sleep may look open and be dead, and timers did not run.
    powerMonitor.on('resume', () => {
      log('info', 'the computer woke')
      sendAll('app.woke', null)
      tell({ kind: 'woke' })
    })
    startNotify()
    startAwake()
    startLogin()
    startBrowsers()
    registerAppHandlers()

    const restart = () =>
      void quit(() => {
        app.relaunch()
        app.exit()
      })
    const actions: TrayActions = {
      panel: () => togglePanel(true),
      open: () => void showApp(),
      newWindow: () => void newWindow(),
      command: (command) => ask({ kind: 'command', command }),
      path: (path) => ask({ kind: 'path', path }),
      update: () => {
        if (updateState().phase === 'ready') return void restartToUpdate()
        ask({ kind: 'path', path: '/settings?section=about&row=updates' })
        void checkForUpdates()
      },
      quit: () => void quit(),
    }
    // The same push as `app.restoreDefaultInterface` from a page. With no window open, one comes and runs the command,
    // which asks for that push: what it changes on this device is kept.
    const restoreInterface = () => (appWindows().length ? sendAll('app.restoreDefaultInterface', null) : actions.command('interface.restore'))
    Menu.setApplicationMenu(buildMenu({ newWindow: actions.newWindow, command: actions.command, restoreInterface, updates: actions.update, record: recordNow, stopRecording, recordStart: () => void recordStart(restart) }))
    startPanel(tellState)
    startUpdates(() => {
      tellState()
      redrawTray()
    })

    const tray = () => startTray(actions, () => updateState().phase === 'ready').then(tellState)
    // The tray starts a program on Linux, which holds this process: the page has its files first. A start with no window
    // needs to know that there is a tray.
    if (first) first.webContents.once('did-stop-loading', () => void tray())
    else {
      await tray()
      if (!hasTray()) newWindow()
    }
    openLinks(links)

    app.on('activate', () => {
      if (!frontWindow()?.isVisible()) showApp()
    })
  })
}
