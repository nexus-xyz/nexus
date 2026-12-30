import { randomUUID } from 'node:crypto'
import { BrowserWindow, session } from 'electron'
import type { AppApi } from '@shared/contract'

type Print = AppApi['app.pdf.print']
type Message = Print['params']
type Page = Extract<Message, { kind: 'page' }>
type Result = Print['result']

const ROOT = 'app://print/'
const POLICY = "default-src 'none'; img-src 'self'; style-src 'unsafe-inline'; form-action 'none'; base-uri 'none'; frame-ancestors 'none'"
const IDLE = 60_000
const MAX_WAIT = 10 * 60_000
// Keep the original name for comparing successive pages.
const titleOf = (name: string) => name.replace(/[\p{Cc}\p{Cf}]/gu, '')
const reject = (event: Electron.Event) => event.preventDefault()

// Read only the PNG or baseline JPEG header. The isolated renderer decodes the pixels.
function header(data: Uint8Array) {
  if (!(data instanceof Uint8Array) || !(data.buffer instanceof ArrayBuffer) || data.byteLength !== data.buffer.byteLength ||
      data.length < 24 || data.length > 64 * 1024 * 1024) return
  const bytes = new DataView(data.buffer)
  if (data.length >= 33 && bytes.getUint32(0) === 0x89504e47 && bytes.getUint32(4) === 0x0d0a1a0a &&
      bytes.getUint32(8) === 13 && bytes.getUint32(12) === 0x49484452) {
    return { type: 'image/png', w: bytes.getUint32(16), h: bytes.getUint32(20) }
  }
  if (bytes.getUint16(0) !== 0xffd8) return
  const end = Math.min(data.length, 65536)
  for (let i = 2; i + 9 < end;) {
    const marker = bytes.getUint16(i)
    const length = bytes.getUint16(i + 2)
    if (length < 2 || i + 2 + length > end) return
    if (marker === 0xffc0 && length === 17 && data[i + 4] === 8 && data[i + 9] === 3) {
      return { type: 'image/jpeg', w: bytes.getUint16(i + 7), h: bytes.getUint16(i + 5) }
    }
    if (marker !== 0xffdb && marker !== 0xffc4 && marker !== 0xfffe && !(marker >= 0xffe0 && marker <= 0xffef)) return
    i += 2 + length
  }
}

function picture({ data, width, height }: Page) {
  const info = header(data)
  if (!info || !Number.isFinite(width) || !Number.isFinite(height) || width <= 0 || height <= 0) return
  const { w, h } = info
  if (!w || !h || w > 16384 || h > 16384 || w * h > 16_000_000) return
  // The same whole dpi must explain both rounded canvas dimensions.
  const dpi = Math.min(300, Math.floor(Math.min(w / width, h / height) * 72 + 1e-7))
  if (dpi >= 200 && Math.ceil(width * (dpi / 72)) === w && Math.ceil(height * (dpi / 72)) === h) return info
}

function response(body: BodyInit, type: string) {
  return new Response(body, { headers: {
    'Content-Type': type, 'Cache-Control': 'no-store', 'Content-Security-Policy': POLICY, 'X-Content-Type-Options': 'nosniff',
  } })
}

// Run only in an isolated world. Page scripts stay disabled, and the window never receives PDF bytes.
const decode = (index: number, count: number) => `(async () => {
  if (document.images.length !== ${count}) return null
  const image = document.images[${index}]
  await image.decode()
  return [image.naturalWidth, image.naturalHeight]
})()`

let current: Job | undefined

class Job {
  private readonly partition = session.fromPartition('print-' + randomUUID(), { cache: false })
  private window?: BrowserWindow
  private timer?: ReturnType<typeof setTimeout>
  private resolve!: (result: Result) => void
  private readonly ended = new Promise<Result>(done => { this.resolve = done })
  private readonly sender: Electron.WebContents
  private readonly sizes: (readonly [number, number])[] = []
  private readonly stream = new TransformStream<Uint8Array>()
  private readonly writer = this.stream.writable.getWriter()
  private readonly encoder = new TextEncoder()
  private loaded?: Promise<void>
  private pending?: { url: string; data: Uint8Array<ArrayBuffer>; type: string; sent(): void }
  private opened = false
  private bytes = 0
  private pixels = 0
  private phase: 'collecting' | 'sending' | 'ready' | 'printing' | 'closed' = 'collecting'

  constructor(readonly owner: BrowserWindow, readonly id: string, readonly name: string, readonly pages: number) {
    this.sender = owner.webContents
  }

  fail = () => this.close('failed')
  private navigating = (event: Electron.WebContentsDidStartNavigationEventParams) => {
    if (event.isMainFrame && !event.isSameDocument) this.fail()
  }
  private deadline(ms = IDLE) {
    clearTimeout(this.timer)
    this.timer = setTimeout(this.fail, ms)
  }
  private focusChanged = () => {
    if (this.phase === 'ready') this.deadline(this.owner.isFocused() ? IDLE : MAX_WAIT)
  }
  private close(result: Result) {
    if (this.phase === 'closed') return
    this.phase = 'closed'
    clearTimeout(this.timer)
    this.pending = undefined
    this.owner.off('closed', this.fail).off('focus', this.focusChanged).off('blur', this.focusChanged)
    this.sender.off('destroyed', this.fail).off('render-process-gone', this.fail).off('did-start-navigation', this.navigating)
    // Release the job first: a cleanup step that throws must not leave every later print refused.
    current = undefined
    this.resolve(result)
    for (const step of [
      () => { if (this.window && !this.window.isDestroyed()) this.window.destroy() },
      // A job refused before its window opened has no handler, and Electron throws for taking one away.
      () => { if (this.partition.protocol.isProtocolHandled('app')) this.partition.protocol.unhandle('app') },
      () => this.partition.webRequest.onBeforeRequest(null),
      () => this.partition.off('will-download', reject),
      () => void this.writer.abort().catch(() => {}),
      () => void this.partition.clearData().catch(() => {}),
    ]) {
      try { step() } catch { /* The other steps still run. */ }
    }
  }

  private open() {
    const own = this.partition
    own.setPermissionCheckHandler(() => false)
    own.setPermissionRequestHandler((_wc, _type, answer) => answer(false))
    own.setDevicePermissionHandler(() => false)
    own.setDisplayMediaRequestHandler((_request, answer) => answer({}))
    own.on('will-download', reject)
    const allowed = (url: string) => (!this.opened && url === ROOT) || url === this.pending?.url
    own.webRequest.onBeforeRequest(({ url, method }, answer) => answer({ cancel: method !== 'GET' || !allowed(url) }))
    own.protocol.handle('app', ({ url, method }) => {
      if (method !== 'GET' || !allowed(url)) return new Response(null, { status: 403 })
      if (url === ROOT) {
        this.opened = true
        return response(this.stream.readable, 'text/html')
      }
      const { data, sent, type } = this.pending!
      this.pending = undefined
      sent()
      return response(data, type)
    })
    const win = this.window = new BrowserWindow({ show: false, webPreferences: {
      session: own, javascript: false, sandbox: true, contextIsolation: true, plugins: false, disableDialogs: true,
      webSecurity: true, webviewTag: false, navigateOnDragDrop: false,
      nodeIntegration: false, nodeIntegrationInWorker: false, nodeIntegrationInSubFrames: false,
    } })
    const contents = win.webContents
    contents.setWindowOpenHandler(() => ({ action: 'deny' }))
    contents.on('will-redirect', reject).on('will-frame-navigate', reject).on('will-navigate', reject).on('will-attach-webview', reject)
    contents.once('render-process-gone', this.fail)
    win.once('closed', this.fail)
    this.owner.once('closed', this.fail)
    this.sender.once('destroyed', this.fail).once('render-process-gone', this.fail).on('did-start-navigation', this.navigating)
    this.loaded = win.loadURL(ROOT).catch(this.fail)
    const clean = titleOf(this.name)
    const title = (/\.pdf$/i.test(clean) ? clean : clean + '.pdf').replaceAll('&', '&amp;').replaceAll('<', '&lt;')
    const html = `<!doctype html><meta charset=utf-8><title>${title}</title><style>html,body{margin:0}img{display:block;break-inside:avoid}</style><body>`
    // Give the HTML parser enough bytes to start requesting images before the stream closes.
    void this.writer.write(this.encoder.encode(html.padEnd(2048))).catch(this.fail)
  }

  private async add(page: Page) {
    const { name, pages, page: n, data, width, height } = page
    const size = picture(page)
    if (this.phase !== 'collecting' || name !== this.name || pages !== this.pages || n !== this.sizes.length + 1 || n > pages ||
        !size || (this.bytes += data.length) > 512 * 1024 * 1024 || (this.pixels += size.w * size.h) > 6_000_000_000) return this.fail()
    this.phase = 'sending'
    this.deadline()
    if (!this.window) this.open()
    const sent = new Promise<void>(done => {
      this.pending = { data: data as Uint8Array<ArrayBuffer>, url: ROOT + n, type: size.type, sent: done }
    })
    this.sizes.push([size.w, size.h])
    const html = `<style>@page p${n}{size:${width}pt ${height}pt;margin:0}#p${n}{page:p${n};width:${width}pt;height:${height}pt}</style><img id=p${n} src="/${n}">`
    await this.writer.write(this.encoder.encode(html))
    await sent
    if (n === pages) {
      await this.writer.close()
      await this.loaded
      for (const [index, [w, h]] of this.sizes.entries()) {
        if (current !== this) return
        this.deadline()
        const code = decode(index, pages)
        const size = await this.window!.webContents.executeJavaScriptInIsolatedWorld(1001, [{ code }])
        if (!Array.isArray(size) || size.length !== 2 || size[0] !== w || size[1] !== h) return this.fail()
      }
    }
    if (current !== this) return
    this.phase = n === pages ? 'ready' : 'collecting'
    if (this.phase === 'ready') {
      this.owner.on('focus', this.focusChanged).on('blur', this.focusChanged)
      this.focusChanged()
    } else this.deadline()
    return 'ready' as const
  }

  async receive(message: Message): Promise<Result> {
    if (this.phase === 'printing') return 'failed'
    if (message.kind === 'page') {
      const ready = await Promise.race([this.add(message).catch(this.fail), this.ended])
      return ready ?? this.ended
    }
    if (message.kind === 'cancel') this.close('canceled')
    else if (message.kind !== 'finish' || this.phase !== 'ready' || !this.owner.isFocused()) this.fail()
    else {
      this.phase = 'printing'
      this.deadline(MAX_WAIT)
      this.window!.webContents.print({ silent: false, printBackground: true }, (ok, reason) =>
        this.close(ok ? 'printed' : reason === 'Print job canceled' ? 'canceled' : 'failed'))
    }
    return this.ended
  }
}

export async function printPdf(message: Message, owner: BrowserWindow | null): Promise<Result> {
  if (!owner || owner.isDestroyed() || !message || typeof message.id !== 'string') return 'failed'
  if (current && (current.owner !== owner || current.id !== message.id)) return 'failed'
  try {
    if (!current) {
      if (message.kind !== 'page' || message.page !== 1 || !/^[a-f0-9]{8}-(?:[a-f0-9]{4}-){3}[a-f0-9]{12}$/i.test(message.id) ||
          !Number.isSafeInteger(message.pages) || message.pages < 1 || message.pages > 10_000 ||
          typeof message.name !== 'string' || message.name.length > 255) return 'failed'
      const title = titleOf(message.name)
      if (!title.replace(/\.pdf$/i, '').trim() || /[\\/]/.test(title)) return 'failed'
      current = new Job(owner, message.id, message.name, message.pages)
    }
    return await current.receive(message)
  } catch {
    if (current?.owner === owner && current.id === message.id) current.fail()
    return 'failed'
  }
}
