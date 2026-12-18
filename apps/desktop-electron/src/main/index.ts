import { app, BrowserWindow, Menu, MessageChannelMain, nativeTheme, net, protocol, session, shell, utilityProcess, ipcMain, dialog, type UtilityProcess } from 'electron'
import { join, normalize, sep } from 'node:path'
import { pathToFileURL } from 'node:url'
import { existsSync } from 'node:fs'
import { tmpdir, homedir } from 'node:os'
import type { HostToMain, MainToHost } from '@shared/rpc'
import { buildMenu } from './menu'
import { windowState } from './window-state'

// Its own id, so the experiment installs beside the GPUI app (xyz.nexus.desktop-gpui) and never takes its updates.
app.setAppUserModelId('xyz.nexus.desktop-electron')
app.setName('Nexus')

// Electron renders through Chromium's GPU compositor already; these flags keep scrolling and animation on the
// fast path on Linux too, and opt into the modern platform features we rely on.
app.commandLine.appendSwitch('enable-features', 'CanvasOopRasterization,UseSkiaRenderer,WaylandWindowDecorations')
app.commandLine.appendSwitch('ozone-platform-hint', 'auto')

const isDev = !app.isPackaged && !!process.env.ELECTRON_RENDERER_URL

// The page loads from app://nexus/ rather than file://: a real origin for the CSP, V8 code caching, and no file://
// privileges (the packaged build turns them off with a fuse).
const APP_ORIGIN = 'app://nexus'
protocol.registerSchemesAsPrivileged([{ scheme: 'app', privileges: { standard: true, secure: true, supportFetchAPI: true, codeCache: true } }])

const CSP =
  "default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob: https:; connect-src 'self'; font-src 'self' data:; object-src 'none'; base-uri 'none'; frame-ancestors 'none'"

function serveRenderer() {
  const root = join(__dirname, '../renderer')
  protocol.handle('app', async (request) => {
    const { host, pathname } = new URL(request.url)
    const file = normalize(join(root, decodeURIComponent(pathname === '/' ? '/index.html' : pathname)))
    if (host !== 'nexus' || (file !== root && !file.startsWith(root + sep))) return new Response('not found', { status: 404 })
    const res = await net.fetch(pathToFileURL(file).toString())
    const headers = new Headers(res.headers)
    headers.set('Content-Security-Policy', CSP)
    return new Response(res.body, { status: res.status, headers })
  })
}

if (!app.requestSingleInstanceLock()) {
  app.quit()
  process.exit(0)
}

let host: UtilityProcess | null = null
const windows = new Set<BrowserWindow>()

function hostBinary(): string | null {
  const name = process.platform === 'win32' ? 'nexus-host.exe' : 'nexus-host'
  const candidates = [
    process.env.NEXUS_HOST_BINARY,
    join(process.resourcesPath ?? '', 'bin', name),
    join(app.getAppPath(), 'resources', 'bin', name),
  ].filter((p): p is string => !!p)
  return candidates.find((p) => existsSync(p)) ?? null
}

function startHost(): UtilityProcess {
  const proc = utilityProcess.fork(join(__dirname, 'host.js'), [], {
    serviceName: 'Nexus Host',
    stdio: 'inherit',
    env: { ...process.env },
  })
  const config: MainToHost = {
    kind: 'config',
    appVersion: app.getVersion(),
    platform: process.platform,
    packaged: app.isPackaged,
    paths: {
      userData: app.getPath('userData'),
      hostBinary: hostBinary(),
      home: homedir(),
      runtimeDir: process.env.XDG_RUNTIME_DIR ?? tmpdir(),
    },
  }
  proc.postMessage(config)
  proc.on('message', (msg: HostToMain) => {
    switch (msg.kind) {
      case 'open-external':
        if (/^https?:\/\//.test(msg.url)) void shell.openExternal(msg.url)
        break
      case 'log':
        console[msg.level](`[host] ${msg.message}`)
        break
      case 'badge':
        app.setBadgeCount(msg.count)
        break
    }
  })
  proc.on('exit', (code) => {
    console.warn(`[host] exited with ${code}; restarting`)
    host = null
    if (!quitting) {
      host = startHost()
      for (const win of windows) connectWindow(win)
    }
  })
  return proc
}

function connectWindow(win: BrowserWindow) {
  if (!host) return
  const { port1, port2 } = new MessageChannelMain()
  host.postMessage({ kind: 'attach', windowId: win.id } satisfies MainToHost, [port1])
  win.webContents.postMessage('host-port', null, [port2])
}

function themeBackground() {
  return nativeTheme.shouldUseDarkColors ? '#101820' : '#f7f7f5'
}

function createWindow() {
  const state = windowState.load()
  const mac = process.platform === 'darwin'
  const win = new BrowserWindow({
    ...state.bounds,
    minWidth: 760,
    minHeight: 520,
    show: false,
    title: 'Nexus',
    backgroundColor: themeBackground(),
    titleBarStyle: mac ? 'hiddenInset' : 'hidden',
    trafficLightPosition: mac ? { x: 16, y: 16 } : undefined,
    titleBarOverlay: mac ? undefined : { color: '#00000000', symbolColor: nativeTheme.shouldUseDarkColors ? '#e8e8e8' : '#1a1a1a', height: 44 },
    vibrancy: mac ? 'sidebar' : undefined,
    visualEffectState: mac ? 'followWindow' : undefined,
    backgroundMaterial: process.platform === 'win32' ? 'mica' : undefined,
    webPreferences: {
      preload: join(__dirname, '../preload/index.cjs'),
      sandbox: true,
      contextIsolation: true,
      nodeIntegration: false,
      webSecurity: true,
      spellcheck: true,
      v8CacheOptions: 'bypassHeatCheck',
      backgroundThrottling: false,
    },
  })
  if (state.maximized) win.maximize()
  windowState.track(win)
  windows.add(win)

  // Show only once the first frame with real content is painted: no white flash, no layout jump.
  win.once('ready-to-show', () => win.show())

  win.webContents.on('did-finish-load', () => connectWindow(win))
  // A crashed page reloads; the host process kept every session link, so nothing is lost.
  win.webContents.on('render-process-gone', (_e, details) => {
    console.error(`[window] renderer gone: ${details.reason} (${details.exitCode})`)
    if (details.reason !== 'clean-exit' && !win.isDestroyed()) win.webContents.reload()
  })
  win.on('closed', () => {
    windows.delete(win)
    host?.postMessage({ kind: 'detach', windowId: win.id } satisfies MainToHost)
  })

  // The app never navigates away from itself. Links open in the person's browser.
  win.webContents.setWindowOpenHandler(({ url }) => {
    if (/^https?:\/\//.test(url)) void shell.openExternal(url)
    return { action: 'deny' }
  })
  win.webContents.on('will-navigate', (event, url) => {
    if (url !== win.webContents.getURL()) {
      event.preventDefault()
      if (/^https?:\/\//.test(url)) void shell.openExternal(url)
    }
  })

  if (isDev) void win.loadURL(process.env.ELECTRON_RENDERER_URL!)
  else void win.loadURL(`${APP_ORIGIN}/index.html`)
  return win
}

function hardenSession() {
  const ses = session.defaultSession
  // Nothing in the app needs camera, mic, location or notifications prompts from web content yet.
  ses.setPermissionRequestHandler((_wc, permission, cb) => cb(permission === 'clipboard-sanitized-write'))
  ses.webRequest.onHeadersReceived((details, cb) => {
    const csp = isDev
      ? "default-src 'self'; script-src 'self' 'unsafe-inline' 'unsafe-eval'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob: https:; connect-src 'self' ws: http://localhost:*; font-src 'self' data:"
      : CSP
    cb({ responseHeaders: { ...details.responseHeaders, 'Content-Security-Policy': [csp] } })
  })
}

let quitting = false

app.on('second-instance', () => {
  const win = [...windows][0]
  if (win) {
    if (win.isMinimized()) win.restore()
    win.focus()
  } else createWindow()
})

ipcMain.handle('app:pick-folder', async (event) => {
  const win = BrowserWindow.fromWebContents(event.sender)
  const result = await dialog.showOpenDialog(win!, { properties: ['openDirectory', 'createDirectory'] })
  return result.canceled ? null : (result.filePaths[0] ?? null)
})
ipcMain.handle('app:open-external', (_e, url: string) => {
  if (typeof url === 'string' && /^https?:\/\//.test(url)) return shell.openExternal(url)
})
ipcMain.handle('app:show-in-folder', (_e, path: string) => {
  if (typeof path === 'string') shell.showItemInFolder(path)
})
ipcMain.handle('app:new-window', () => {
  createWindow()
})
ipcMain.on('app:theme', (event, theme: 'system' | 'light' | 'dark') => {
  nativeTheme.themeSource = theme
  const win = BrowserWindow.fromWebContents(event.sender)
  if (win && process.platform !== 'darwin') {
    win.setTitleBarOverlay({ color: '#00000000', symbolColor: nativeTheme.shouldUseDarkColors ? '#e8e8e8' : '#1a1a1a' })
  }
})
ipcMain.handle('app:info', () => ({ version: app.getVersion(), platform: process.platform }))

app.whenReady().then(() => {
  serveRenderer()
  hardenSession()
  host = startHost()
  Menu.setApplicationMenu(buildMenu({ newWindow: createWindow, send: (channel) => BrowserWindow.getFocusedWindow()?.webContents.send('menu', channel) }))
  createWindow()
  app.on('activate', () => {
    if (windows.size === 0) createWindow()
  })
})

app.on('before-quit', () => {
  quitting = true
  // The host process closes its sockets; the background service and its agents keep running.
  host?.kill()
})

app.on('window-all-closed', () => {
  if (process.platform !== 'darwin') app.quit()
})
