import { EventEmitter } from 'node:events'
import { runInNewContext } from 'node:vm'
import type { BrowserWindow } from 'electron'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { printPdf } from './pdfPrint'

const mock = vi.hoisted(() => ({ create: vi.fn(), partition: vi.fn() }))
vi.mock('electron', () => ({
  BrowserWindow: class { constructor(options: unknown) { return mock.create(options) } },
  session: { fromPartition: mock.partition },
}))

const id = 'a7bb08b4-ccad-4965-957a-2d72dcb787df'
const finish = { id, kind: 'finish' } as const
const cancel = { id, kind: 'cancel' } as const

// Only the header is read in main. The window stands in for the image decoder and the print dialog.
function image(w = 300, h = 600) {
  return Uint8Array.from([255, 216, 255, 224, 0, 4, 0, 0, 255, 192, 0, 17, 8, h >> 8, h, w >> 8, w, 3, 1, 34, 0, 2, 17, 1, 3, 17, 1, 255, 217])
}
const sheet = { id, kind: 'page', name: 'Book & notes.pdf', page: 1, pages: 1, width: 72, height: 144, data: image() } as const
// As Electron does: taking away a handler that was never added throws.
function protocol() {
  const handled = new Set<string>()
  return {
    handle: vi.fn((scheme: string, _handler: (request: { url: string; method: string }) => Response) => { handled.add(scheme) }),
    unhandle: vi.fn((scheme: string) => { if (!handled.delete(scheme)) throw new Error('Failed to unhandle protocol: ' + scheme) }),
    isProtocolHandled: (scheme: string) => handled.has(scheme),
  }
}
function environment() {
  const own = Object.assign(new EventEmitter(), {
    protocol: protocol(), webRequest: { onBeforeRequest: vi.fn() },
    setPermissionCheckHandler: vi.fn(), setPermissionRequestHandler: vi.fn(),
    setDevicePermissionHandler: vi.fn(), setDisplayMediaRequestHandler: vi.fn(),
    clearData: vi.fn(async () => {}),
  })
  const contents = Object.assign(new EventEmitter(), {
    setWindowOpenHandler: vi.fn(), executeJavaScriptInIsolatedWorld: vi.fn().mockResolvedValue([300, 600]),
    print: vi.fn((_options, answer) => answer(true)),
  })
  const get = (path: string): Response => own.protocol.handle.mock.calls[0]![1]({ url: 'app://print/' + path, method: 'GET' })
  let html: Promise<string>
  const win = Object.assign(new EventEmitter(), {
    webContents: contents, loadURL: vi.fn(async () => { html = get('').text(); await html }), destroy: vi.fn(), isDestroyed: () => false,
  })
  const owner = Object.assign(new EventEmitter(), { webContents: new EventEmitter(), isDestroyed: () => false, isFocused: (): boolean => true })
  mock.create.mockReturnValue(win)
  mock.partition.mockReturnValue(own)
  const send = (msg: unknown) => printPdf(msg as Parameters<typeof printPdf>[0], owner as unknown as BrowserWindow)
  const add = async (changes = {}) => {
    const page = { ...sheet, ...changes }
    const result = send(page)
    expect(get(String(page.page)).status).toBe(200)
    return result
  }
  return { own, contents, win, owner, send, add, get, html: () => html }
}
let env: ReturnType<typeof environment>
beforeEach(() => { vi.useFakeTimers(); env = environment() })
afterEach(async () => {
  await env.send(cancel)
  vi.useRealTimers()
  vi.clearAllMocks()
})

it('accepts only a private, scriptless window with no app access or way out', async () => {
  expect(await env.add()).toBe('ready')
  const options = mock.create.mock.calls[0]![0]
  expect(options.show).toBe(false)
  expect(options.webPreferences).toMatchObject({
    session: env.own, sandbox: true, contextIsolation: true, javascript: false, plugins: false, disableDialogs: true,
    nodeIntegration: false, nodeIntegrationInWorker: false, nodeIntegrationInSubFrames: false, webSecurity: true, webviewTag: false,
  })
  expect(options.webPreferences.preload).toBeUndefined()
  expect(mock.partition.mock.calls[0]![0]).not.toMatch(/^persist:/)
  expect(env.own.setPermissionCheckHandler.mock.calls[0]![0]()).toBe(false)
  const reply = vi.fn()
  env.own.setPermissionRequestHandler.mock.calls[0]![0](null, 'camera', reply)
  expect(reply).toHaveBeenCalledWith(false)
  expect(env.contents.setWindowOpenHandler.mock.calls[0]![0]()).toEqual({ action: 'deny' })
  for (const action of ['will-redirect', 'will-navigate', 'will-frame-navigate', 'will-attach-webview', 'will-download']) {
    const preventDefault = vi.fn()
    ;(action === 'will-download' ? env.own : env.contents).emit(action, { preventDefault })
    expect(preventDefault).toHaveBeenCalledOnce()
  }
  for (const url of ['https://example.org/', 'file:///page', 'app://nexus/', 'app://print/1']) {
    const answer = vi.fn()
    env.own.webRequest.onBeforeRequest.mock.calls[0]![0]({ url, method: 'GET' }, answer)
    expect(answer).toHaveBeenCalledWith({ cancel: true })
  }
  expect(env.get('1').ok).toBe(false)
  expect(env.get('').ok).toBe(false)
  const html = await env.html()
  expect(html).toContain('<title>Book &amp; notes.pdf</title>')
  expect(html).toContain('72pt 144pt')
  expect(env.contents.print).not.toHaveBeenCalled()
  expect(await env.send(finish)).toBe('printed')
  expect(env.contents.print).toHaveBeenCalledOnce()
  expect(env.contents.print.mock.calls[0]![0]).toMatchObject({ silent: false })
  expect(env.win.destroy).toHaveBeenCalledOnce()
  expect(env.own.clearData).toHaveBeenCalledOnce()
})

it.each([
  { name: '../paper.pdf' }, { name: 'a\\b.pdf' }, { name: 'x'.repeat(256) + '.pdf' },
  { name: 8 }, { id: '' }, { page: 2 }, { pages: 0 }, { pages: 1.5 }, { pages: 999999 },
  { width: NaN }, { width: '72' }, { height: -1 }, { height: 145 }, { data: new Uint8Array(25) },
  { data: image(301, 800) }, { data: image(199, 398) }, { data: image(350, 700) },
  { data: image(4500, 4500), width: 1080, height: 1080 },
  { data: image().subarray(0, 15) }, { data: new Uint8Array(new ArrayBuffer(200), 10, 29) },
])('rejects bad metadata and headers before opening a window %#', async changes => {
  expect(await env.send({ ...sheet, ...changes })).toBe('failed')
  expect(mock.create).not.toHaveBeenCalled()
})

it('keeps each sender and id out of the other job', async () => {
  expect(await env.add({ pages: 2 })).toBe('ready')
  const second = environment()
  for (const message of [sheet, finish, cancel]) {
    expect(await second.send(message)).toBe('failed')
    expect(await env.send({ ...message, id: '923ef192-c32b-48ec-b0bb-486c0ad87fc2' })).toBe('failed')
  }
  expect(env.win.destroy).not.toHaveBeenCalled()
  expect(await env.add({ page: 2, pages: 2 })).toBe('ready')
  expect(await env.send(finish)).toBe('printed')
})

it.each([{ page: 1 }, { name: 'Other.pdf' }, { pages: 3 }, { page: 3 }, { data: null }])('ends an invalid continuation %#', async patch => {
  await env.add({ pages: 2 })
  expect(await env.send({ ...sheet, page: 2, pages: 2, ...patch })).toBe('failed')
  expect(env.win.destroy).toHaveBeenCalledOnce()
  expect(env.contents.print).not.toHaveBeenCalled()
})

it('refuses an early finish instead of printing a partial book', async () => {
  await env.add({ pages: 2 })
  expect(await env.send(finish)).toBe('failed')
  expect(env.contents.print).not.toHaveBeenCalled()
  expect(env.win.destroy).toHaveBeenCalledOnce()
})

it.each([[], [300, 0], [301, 600], [300, 600, 300], null].map(size => ({ size })))('rejects a missing or wrong decoded size %#', async ({ size }) => {
  env.contents.executeJavaScriptInIsolatedWorld.mockResolvedValue(size)
  expect(await env.add()).toBe('failed')
  expect(await env.send(finish)).toBe('failed')
  expect(env.contents.print).not.toHaveBeenCalled()
})

it.each(['delivery', 'load', 'decode', 'print'])('ends a stalled %s and releases the job', async stage => {
  const hang = new Promise<never>(() => {})
  if (stage === 'load') env.win.loadURL.mockReturnValue(hang)
  if (stage === 'decode') env.contents.executeJavaScriptInIsolatedWorld.mockReturnValue(hang)
  if (stage === 'print') env.contents.print.mockImplementation(() => {})
  const sent = stage === 'delivery' ? env.send(sheet) : env.add()
  if (stage === 'print') expect(await sent).toBe('ready')
  const result = stage === 'print' ? env.send(finish) : sent
  await vi.advanceTimersByTimeAsync(15 * 60_000)
  expect(await result).toBe('failed')
  expect(env.win.destroy).toHaveBeenCalledOnce()
  expect(env.own.clearData).toHaveBeenCalledOnce()
})

it.each(['closed', 'render-process-gone', 'did-start-navigation', 'destroyed', 'window crash', 'idle'])('discards the book on %s', async event => {
  await env.add({ pages: 2 })
  if (event === 'idle') await vi.advanceTimersByTimeAsync(60_000)
  else if (event === 'closed') env.owner.emit('closed')
  else if (event === 'window crash') env.contents.emit('render-process-gone')
  else env.owner.webContents.emit(event, { isMainFrame: true, isSameDocument: false })
  expect(env.win.destroy).toHaveBeenCalledOnce()
  expect(env.own.clearData).toHaveBeenCalledOnce()
  expect(await env.send(finish)).toBe('failed')
  expect(env.contents.print).not.toHaveBeenCalled()
})

it('cancels even while the final image is being decoded', async () => {
  env.contents.executeJavaScriptInIsolatedWorld.mockReturnValue(new Promise(() => {}))
  const sent = env.add()
  await vi.advanceTimersByTimeAsync(1)
  expect(await env.send(cancel)).toBe('canceled')
  expect(await sent).toBe('canceled')
  expect(env.contents.print).not.toHaveBeenCalled()
  expect(env.win.destroy).toHaveBeenCalledOnce()
})

it('never submits a background window to the system', async () => {
  expect(await env.add()).toBe('ready')
  env.owner.isFocused = () => false
  expect(await env.send(finish)).toBe('failed')
  expect(env.contents.print).not.toHaveBeenCalled()
})

it('discards a job if the print API throws', async () => {
  expect(await env.add()).toBe('ready')
  env.contents.print.mockImplementation(() => { throw new Error('unavailable') })
  expect(await env.send(finish)).toBe('failed')
  expect(env.win.destroy).toHaveBeenCalledOnce()
  expect(env.own.clearData).toHaveBeenCalledOnce()
})

it('counts the actual pixels across the book, even though each sheet fits', async () => {
  const large = { data: image(4000, 4000), width: 1440, height: 1440, pages: 376 }
  for (let page = 1; page < large.pages; page++) expect(await env.add({ ...large, page })).toBe('ready')
  expect(await env.send({ ...sheet, ...large, page: large.pages })).toBe('failed')
  expect(env.win.destroy).toHaveBeenCalledOnce()
  expect(env.contents.print).not.toHaveBeenCalled()
})

it('checks both the single picture and total encoded byte limits before delivery', async () => {
  const size = 64 * 1024 * 1024
  const tooMuch = new Uint8Array(size + 1)
  tooMuch.set(image())
  expect(await env.send({ ...sheet, data: tooMuch })).toBe('failed')
  expect(mock.create).not.toHaveBeenCalled()
  // Reuse one buffer without retaining eight copies in test responses.
  const data = new Uint8Array(size)
  data.set(image())
  vi.stubGlobal('Response', class extends Response {
    constructor(body: BodyInit, init: ResponseInit) { super(body instanceof Uint8Array ? null : body, init) }
  })
  try {
    for (let page = 1; page <= 8; page++) expect(await env.add({ data, pages: 9, page })).toBe('ready')
    expect(await env.send({ ...sheet, pages: 9, page: 9 })).toBe('failed')
    expect(env.win.destroy).toHaveBeenCalledOnce()
    expect(env.contents.print).not.toHaveBeenCalled()
  } finally {
    vi.unstubAllGlobals()
  }
})

it('rejects an undecodable last page before asking the system to print', async () => {
  env.contents.executeJavaScriptInIsolatedWorld.mockRejectedValueOnce(new Error('broken picture'))
  expect(await env.add()).toBe('failed')
  expect(await env.send(finish)).toBe('failed')
  expect(env.contents.print).not.toHaveBeenCalled()
  expect(env.own.clearData).toHaveBeenCalledOnce()
})

it.each([['Print job canceled', 'canceled'], ['Printing failed', 'failed']])('closes after the system reports %s', async (reason, result) => {
  env.contents.print.mockImplementation((_options, callback) => callback(false, reason))
  expect(await env.add()).toBe('ready')
  expect(await env.send(finish)).toBe(result)
  expect(env.win.destroy).toHaveBeenCalledOnce()
  expect(env.own.clearData).toHaveBeenCalledOnce()
})

it('keeps a fully decoded job for the owner to come back, then accepts finish', async () => {
  env.owner.isFocused = () => false
  expect(await env.add()).toBe('ready')
  await vi.advanceTimersByTimeAsync(90_000)
  expect(env.win.destroy).not.toHaveBeenCalled()
  expect(env.contents.print).not.toHaveBeenCalled()
  env.owner.isFocused = () => true
  env.owner.emit('focus')
  expect(await env.send(finish)).toBe('printed')
})

it('lets a person cancel a ready job while away and frees the window', async () => {
  await env.add()
  env.owner.isFocused = () => false
  env.owner.emit('blur')
  await vi.advanceTimersByTimeAsync(120_000)
  expect(await env.send(cancel)).toBe('canceled')
  expect(env.win.destroy).toHaveBeenCalledOnce()
  expect(env.contents.print).not.toHaveBeenCalled()
})

it('resumes the idle limit when the person returns', async () => {
  env.owner.isFocused = () => false
  await env.add()
  await vi.advanceTimersByTimeAsync(90_000)
  env.owner.isFocused = () => true
  env.owner.emit('focus')
  await vi.advanceTimersByTimeAsync(59_999)
  expect(env.win.destroy).not.toHaveBeenCalled()
  await vi.advanceTimersByTimeAsync(1)
  expect(env.win.destroy).toHaveBeenCalledOnce()
})

it('never holds a decoded book beyond ten minutes in the background', async () => {
  await env.add()
  env.owner.isFocused = () => false
  env.owner.emit('blur')
  await vi.advanceTimersByTimeAsync(599_999)
  expect(env.win.destroy).not.toHaveBeenCalled()
  await vi.advanceTimersByTimeAsync(1)
  expect(env.win.destroy).toHaveBeenCalledOnce()
  expect(env.contents.print).not.toHaveBeenCalled()
})

it('keeps the one minute limit on an unfinished book even in the background', async () => {
  await env.add({ pages: 2 })
  env.owner.isFocused = () => false
  env.owner.emit('blur')
  await vi.advanceTimersByTimeAsync(60_000)
  expect(env.win.destroy).toHaveBeenCalledOnce()
})

function png(w = 300, h = 600) {
  const bytes = Uint8Array.from([137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 0, 0, 0, 0, 0, 8, 6, 0, 0, 0, 0, 0, 0, 0])
  const header = new DataView(bytes.buffer)
  header.setUint32(16, w)
  header.setUint32(20, h)
  return bytes
}

it('delivers each image once with its own checked media type', async () => {
  const first = env.send({ ...sheet, pages: 2, data: png() })
  expect(env.get('1').headers.get('content-type')).toBe('image/png')
  expect(await first).toBe('ready')
  const second = env.send({ ...sheet, pages: 2, page: 2 })
  expect(env.get('2').headers.get('content-type')).toBe('image/jpeg')
  expect(await second).toBe('ready')
  expect(await env.send(finish)).toBe('printed')
})

it.each([png(200, 600), png(0, 0), png(0xffffffff, 100), png().slice(0, 24), png().fill(0, 8, 16), png().fill(0, 0, 8)])('rejects malformed PNG header %#', async data => {
  expect(await env.send({ ...sheet, data })).toBe('failed')
  expect(mock.create).not.toHaveBeenCalled()
})

it('gives each picture a full minute to decode, even when the book takes longer', async () => {
  const images = [1, 2].map(() => ({
    naturalWidth: 300, naturalHeight: 600,
    decode: vi.fn(() => new Promise<void>(done => setTimeout(done, 40_000))),
  }))
  env.contents.executeJavaScriptInIsolatedWorld.mockImplementation((_world, [{ code }]) => runInNewContext(code, { document: { images } }))
  expect(await env.add({ pages: 2 })).toBe('ready')
  const ready = env.add({ page: 2, pages: 2 })
  await vi.advanceTimersByTimeAsync(80_000)
  expect(await ready).toBe('ready')
  for (const image of images) expect(image.decode).toHaveBeenCalledOnce()
  expect(await env.send(finish)).toBe('printed')
})

it.each([
  ['notes', 'notes.pdf'],
  ['a\nb.pdf', 'ab.pdf'],
  ['a\u0000b.pdf', 'ab.pdf'],
  ['ab\u202e.pdf', 'ab.pdf'],
  ['a\u2066b.pdf', 'ab.pdf'],
  ['ab\u200f.pdf', 'ab.pdf'],
  ['soft\u00adhyphen.pdf', 'softhyphen.pdf'],
  ['می\u200cروم.pdf', 'میروم.pdf'],
  ['🧑\u200d🔬 & notes.pdf', '🧑🔬 &amp; notes.pdf'],
])('removes control and format characters from the print title: %s', async (name, title) => {
  const adding = env.send({ ...sheet, name })
  expect(mock.create).toHaveBeenCalledOnce()
  expect(env.get('1').status).toBe(200)
  expect(await adding).toBe('ready')
  expect(await env.html()).toContain(`<title>${title}</title>`)
})

it.each(['', '\u200f', '\u200d.pdf', '   .pdf'])('refuses an empty title: %s', async name => {
  expect(await env.send({ ...sheet, name })).toBe('failed')
  expect(mock.create).not.toHaveBeenCalled()
})

it('does not combine two different file names with the same clean title', async () => {
  expect(await env.add({ pages: 2, name: 'ab.pdf' })).toBe('ready')
  expect(await env.send({ ...sheet, pages: 2, page: 2, name: 'a\u200fb.pdf' })).toBe('failed')
  expect(env.contents.print).not.toHaveBeenCalled()
})

it('answers a refused first page and frees the way for the next job', async () => {
  expect(await env.send({ ...sheet, height: 145 })).toBe('failed')
  expect(await env.add()).toBe('ready')
  expect(await env.send(finish)).toBe('printed')
})

it('answers and frees the job when a cleanup step throws', async () => {
  expect(await env.add()).toBe('ready')
  env.own.webRequest.onBeforeRequest.mockImplementationOnce(() => { throw new Error('gone') })
  expect(await env.send(finish)).toBe('printed')
  expect(env.own.protocol.unhandle).toHaveBeenCalledOnce()
  expect(env.own.clearData).toHaveBeenCalledOnce()
  expect(env.win.destroy).toHaveBeenCalledBefore(env.own.protocol.unhandle)
  const second = environment()
  expect(await second.add()).toBe('ready')
  expect(await second.send(cancel)).toBe('canceled')
})
