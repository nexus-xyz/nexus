import { app, net, protocol, session, shell, type IpcMainEvent, type IpcMainInvokeEvent, type WebContents } from 'electron'
import { readFile } from 'node:fs/promises'
import { join, normalize, sep } from 'node:path'
import { pathToFileURL } from 'node:url'
import { log } from './log'
import { mayHear, onlySound } from './microphone'

// What a page may do. The rule: only pages this app shipped, in windows it made, reach main. Everything else (a
// website in the Browser, a popup, a frame) is refused until something here allows it.

export const isDev = !app.isPackaged && !!process.env.ELECTRON_RENDERER_URL

// The page loads from app://nexus/ rather than file://: a real origin for the CSP, V8 code caching, and no file://
// privileges (the packaged build turns them off with a fuse).
const ORIGIN = isDev ? new URL(process.env.ELECTRON_RENDERER_URL!).origin : 'app://nexus'
export const pageUrl = (search = '') => `${isDev ? process.env.ELECTRON_RENDERER_URL! : `${ORIGIN}/index.html`}${search}`

const CSP = [
  "default-src 'self'",
  "script-src 'self' 'wasm-unsafe-eval'",
  "style-src 'self' 'unsafe-inline'",
  // Nothing from the web: an agent's text could send data out in the address of a picture. See pictures.ts.
  "img-src 'self' data: blob:",
  // A video of the session's folder, read into memory (features/files).
  "media-src 'self' blob:",
  "connect-src 'self'",
  "font-src 'self' data:",
  "object-src 'none'",
  // Artifacts and PDF readers, each in a sandboxed frame without this app's origin (features/library).
  "frame-src https: app://pdf",
  "form-action 'none'",
  "base-uri 'none'",
  "frame-ancestors 'none'",
].join('; ')
const DEV_CSP =
  "default-src 'self'; script-src 'self' 'unsafe-inline' 'unsafe-eval'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; media-src 'self' blob:; frame-src https:; connect-src 'self' ws: http://localhost:*; font-src 'self' data:"

/** An address of the web, without a name and password in it. */
export function webUrl(text: unknown): string | null {
  if (typeof text !== 'string' || text.length > 20_000 || !URL.canParse(text)) return null
  const url = new URL(text)
  return /^https?:$/.test(url.protocol) && !url.username && !url.password ? url.href : null
}
/** Opens a link in the person's own browser, or their mail app. Nothing else leaves the app. */
export async function openOutside(text: unknown) {
  const url = webUrl(text) ?? (typeof text === 'string' && /^mailto:[^\s]{1,2000}$/i.test(text) ? text : null)
  if (url) await shell.openExternal(url)
}

/** Before `ready`. */
export const claimScheme = () => protocol.registerSchemesAsPrivileged([{ scheme: 'app', privileges: { standard: true, secure: true, supportFetchAPI: true, codeCache: true, corsEnabled: true } }])

const root = join(__dirname, '../renderer')
const TYPES = { html: 'text/html', js: 'text/javascript', css: 'text/css' }

/** The page and what it names are read while Electron still starts: the first draw waits for nothing else here. Each is used once. */
const early = new Map<string, Promise<Response | null>>()
export function readPageEarly() {
  if (isDev) return
  const read = (path: string) => {
    const file = join(root, path)
    const bytes = readFile(file)
    early.set(file, bytes.then((body) => new Response(new Uint8Array(body), { headers: { 'Content-Type': TYPES[path.split('.').pop() as keyof typeof TYPES] } }), () => null))
    return bytes
  }
  void read('index.html').then(
    (page) => [...page.toString().matchAll(/(?:src|href)="\.?\/([^"]+\.(?:js|css))"/g)].forEach(([, path]) => void read(path!).catch(() => {})),
    () => {},
  )
}

const frames = new Map([
  ['pdf', {
    page: 'pdf-reader.html', parent: ORIGIN,
    policy: "default-src 'none'; script-src app://pdf 'wasm-unsafe-eval'; worker-src app://pdf; style-src app://pdf 'unsafe-inline'; img-src app://pdf data: blob:; font-src app://pdf data:; connect-src app://pdf; frame-src app://xfa; form-action 'none'; base-uri 'none'; frame-ancestors app://nexus",
  }],
  ['xfa', {
    page: 'pdf-xfa.html', parent: 'app://pdf',
    policy: "default-src 'none'; script-src app://xfa 'wasm-unsafe-eval'; style-src app://xfa 'unsafe-inline'; img-src blob: data:; font-src blob: data:; form-action 'none'; base-uri 'none'; frame-ancestors app://pdf app://nexus",
  }],
])
function frameHost(url?: string) {
  if (!url || !URL.canParse(url)) return
  const { protocol, host } = new URL(url)
  if (protocol === 'app:' && frames.has(host)) return host
}

// Follow only the frame entry's imports. Other renderer chunks must stay on the app's origin.
async function frameFiles(page: string) {
  const manifest: Record<string, { file: string; imports?: string[]; dynamicImports?: string[]; css?: string[]; assets?: string[] }> = JSON.parse(await readFile(join(root, 'renderer-manifest.json'), 'utf8'))
  const files = new Set(['/' + page])
  const visit = (key: string) => {
    const chunk = manifest[key]
    if (!chunk || files.has('/' + chunk.file)) return
    files.add('/' + chunk.file)
    for (const css of [...(chunk.css ?? []), ...(chunk.assets ?? [])]) files.add('/' + css)
    for (const child of [...(chunk.imports ?? []), ...(chunk.dynamicImports ?? [])]) visit(child)
  }
  visit(page)
  return files
}

export function serveRenderer() {
  const allowed = new Map<string, Promise<Set<string>>>()
  protocol.handle('app', async (request) => {
    let file: string
    const { host, pathname } = new URL(request.url)
    try {
      file = normalize(join(root, decodeURIComponent(pathname === '/' ? '/index.html' : pathname)))
    } catch {
      return new Response('not found', { status: 404 })
    }
    const frame = frames.get(host)
    if (frame && file.startsWith(root + sep)) {
      const files = allowed.get(host) ?? frameFiles(frame.page).catch(() => new Set<string>())
      allowed.set(host, files)
      if ((await files).has(pathname)) {
        const body = await readFile(file).catch(() => null)
        if (body) return new Response(new Uint8Array(body), { headers: {
          'Content-Type': TYPES[pathname.split('.').pop() as keyof typeof TYPES] ?? 'application/octet-stream',
          'Content-Security-Policy': frame.policy,
          'Access-Control-Allow-Origin': '*',
          'X-Content-Type-Options': 'nosniff',
        } })
      }
    }
    if (host !== 'nexus' || !file.startsWith(root + sep) || [...frames.values()].some(({ page }) => file === join(root, page))) return new Response('not found', { status: 404 })
    const ahead = early.get(file)
    early.delete(file)
    const res = (await ahead) ?? (await net.fetch(pathToFileURL(file).toString()).catch(() => null))
    if (!res) return new Response('not found', { status: 404 })
    const headers = new Headers(res.headers)
    headers.set('Content-Security-Policy', CSP)
    headers.set('X-Content-Type-Options', 'nosniff')
    return new Response(res.body, { status: res.status, headers })
  })
}

// ---- Who may call main -----------------------------------------------------------------------------------------

/** What a window is for. The app's own pages only. */
export type Surface = 'app' | 'panel' | 'browser' | 'pill'
const trusted = new Map<number, Surface>()

/** From here on, `contents` may call main. Its page is one of the app's. */
export function trust(contents: WebContents, surface: Surface) {
  const { id } = contents
  trusted.set(id, surface)
  contents.once('destroyed', () => trusted.delete(id))
}
export const isTrusted = ({ id }: WebContents) => trusted.has(id)
export const surfaceFor = ({ id }: WebContents) => trusted.get(id) ?? null
/** The surface of a call. Null: it did not come from the main frame of one of the app's own pages. */
export function surfaceOf({ sender, senderFrame }: IpcMainEvent | IpcMainInvokeEvent): Surface | null {
  const surface = trusted.get(sender.id)
  // A frame that went away has no address, and gets no answer.
  if (!surface || !senderFrame || senderFrame.parent !== null) return null
  return isOwn(senderFrame.url) ? surface : null
}
export const isOwn = (url: string) => (URL.canParse(url) ? `${new URL(url).protocol}//${new URL(url).host}` : '') === ORIGIN

/** The one window that a page of the app may open: an empty one for who presents a deck (features/library/Presenter.tsx). */
export const mayOpen = ({ id }: Pick<WebContents, 'id'>, url: string, name: string) => trusted.has(id) && name === 'nexus-presenter' && (url === '' || url === 'about:blank')

/** Every page starts with no way out: no new window, no other address, no embedded browser. The Browser's tabs get their own rules after (src/main/web). */
export function guardContents() {
  app.on('web-contents-created', (_event, contents) => {
    contents.on('will-attach-webview', (event) => {
      log('warn', 'refused an embedded browser')
      event.preventDefault()
    })
    contents.setWindowOpenHandler(({ url, frameName, referrer }) => {
      if (frameHost(referrer?.url)) return { action: 'deny' }
      if (mayOpen(contents, url, frameName)) return { action: 'allow', overrideBrowserWindowOptions: { title: 'Presenter', autoHideMenuBar: true, webPreferences: { preload: undefined, sandbox: true, contextIsolation: true, nodeIntegration: false } } }
      if (trusted.has(contents.id)) void openOutside(url)
      return { action: 'deny' }
    })
    // The window for a speaker is the app's page writing into an empty one. It goes nowhere, and it is not trusted: it cannot call main.
    contents.on('did-create-window', (win, { url, frameName }) => {
      // A website's own popup, such as a sign-in, has the rules of the Browser.
      if (!mayOpen(contents, url, frameName)) return
      win.webContents.on('will-navigate', (event) => event.preventDefault())
      contents.once('destroyed', () => win.isDestroyed() || win.close())
    })
    const stay = (event: Electron.Event<Electron.WebContentsWillNavigateEventParams>) => {
      if (!trusted.has(contents.id)) return
      const host = frameHost(event.url)
      const frame = host && frames.get(host)
      const parent = event.frame?.parent?.url
      if (!event.isMainFrame && frame && event.url === `app://${host}/${frame.page}` &&
        !frameHost(event.frame?.url) && (frame.parent === ORIGIN ? isOwn(parent ?? '') : frame.parent === 'app://' + frameHost(parent)) &&
        (!event.initiator || event.initiator === event.frame?.parent)) return
      if (host || frameHost(event.frame?.url) || frameHost(event.initiator?.url) ||
          frameHost(event.frame?.origin) || frameHost(event.initiator?.origin)) return event.preventDefault()
      if (isOwn(event.url)) return
      // A sandboxed artifact frame: another origin, no preload, and it cannot move the window.
      if (!event.isMainFrame && event.url.startsWith('https://')) return
      event.preventDefault()
      if (event.isMainFrame) void openOutside(event.url)
    }
    contents.on('will-navigate', stay)
    contents.on('will-frame-navigate', stay)
    contents.on('will-redirect', stay)
  })
}

/** What a permission is asked for, as Chromium tells it: with a request, or with its check. */
export interface Asked {
  /** The page of the frame that asks. */
  requestingUrl?: string
  isMainFrame: boolean
  mediaTypes?: readonly string[]
  mediaType?: string
}

/** The app's own pages may copy text, show an artifact on the whole screen, and hear the person while they dictate or call (./microphone.ts). Nothing else. */
export function permits(contents: Pick<WebContents, 'id'> | null, permission: string, asked: Asked): boolean {
  if (frameHost(asked.requestingUrl) === 'xfa') return false
  if (permission === 'clipboard-sanitized-write') return true
  // Presenting a deck. A frame cannot ask for it itself: it has no `allow`.
  if (permission === 'fullscreen') return contents !== null && trusted.has(contents.id) && asked.isMainFrame && isOwn(asked.requestingUrl ?? '')
  return permission === 'media' && contents !== null && trusted.has(contents.id) && asked.isMainFrame && isOwn(asked.requestingUrl ?? '') && onlySound(asked) && mayHear(contents)
}

export function hardenSession() {
  const own = session.defaultSession
  own.setPermissionRequestHandler((contents, permission, answer, details) => answer(permits(contents, permission, details as Asked)))
  own.setPermissionCheckHandler((contents, permission, _origin, details) => permits(contents, permission, details as Asked))
  own.setDevicePermissionHandler(() => false)
  own.on('will-download', (event) => event.preventDefault())
  // The app's own answers only: a framed artifact keeps the policy its server gave it.
  own.webRequest.onHeadersReceived((details, answer) => answer(isOwn(details.url) ? { responseHeaders: { ...details.responseHeaders, 'Content-Security-Policy': [isDev ? DEV_CSP : CSP] } } : {}))
}
