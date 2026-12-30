import { EventEmitter } from 'node:events'
import { mkdtemp, realpath, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import type { BrowserWindow } from 'electron'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import type { ToPage } from '@shared/film/messages'
import { partsOf, reply } from './draw'
import { Stage } from './stage'

// A page answers only when the test tells it to. No timer can stand in for a draw.
class Port extends EventEmitter {
  other!: Port
  start() {}
  close() { this.other.emit('close') }
  postMessage(data: unknown) { this.other.emit('message', { data }) }
}

const pages: Contents[] = []
const windows: Hidden[] = []
const routes = new Map<string, (request: Request) => Promise<Response>>()
const captures: string[] = []
const picture = (value: string) => ({
  isEmpty: () => false, getSize: () => ({ width: 320, height: 180 }), toJPEG: () => Buffer.from(value),
})

class Contents extends EventEmitter {
  ipc = new EventEmitter()
  mainFrame = {
    postMessage: (_name: string, to: string, [port]: Port[]) => {
      if (to === 'window') {
        this.transport?.close()
        this.transport = port
        return
      }
      if (to !== 'main') return
      this.port = port!
      this.port.on('message', ({ data }) => {
        if (data.kind === 'hold') {
          const held = this.hold?.() ?? { frame: data.frame, playing: false }
          this.port.postMessage({ kind: 'held', id: data.id, revision: data.revision, ...held })
        } else this.requests.push(data)
      })
      this.port.postMessage({ kind: 'ready' })
    },
  }
  hold?: () => unknown
  transport?: Port
  port!: Port
  requests: ToPage[] = []
  url = ''
  value = ''
  destroyed = false
  muted = false
  messages: string[] = []
  constructor() {
    super()
    pages.push(this)
  }
  async loadURL(url: string) { this.url = url }
  getURL() { return this.url }
  setWindowOpenHandler() {}
  setWebRTCIPHandlingPolicy() {}
  invalidate() {}
  setFrameRate() {}
  setAudioMuted(value: boolean) { this.muted = value }
  isFocused() { return false }
  isDestroyed() { return this.destroyed }
  send(channel: string, to?: string) {
    this.messages.push(channel)
    if (channel === 'film-port' && to === 'window') this.transport?.close()
  }
  close() { this.destroyed = true }
  async capturePage() {
    captures.push(this.value)
    return picture(this.value)
  }
  paint(ask: ToPage, revision = ask.parts.revision) {
    this.value = revision
    const frames = ask.kind === 'sheet' ? ask.frames : [ask.frame]
    this.port.postMessage({ kind: 'drawn', id: ask.id, frames, revision, width: 320, height: 180 })
  }
}

class Hidden {
  webContents = new Contents()
  destroyed = false
  constructor() { windows.push(this) }
  setContentSize() {}
  isDestroyed() { return this.destroyed }
  destroy() { this.destroyed = true }
}

vi.mock('electron', () => ({
  get BrowserWindow() { return Hidden },
  WebContentsView: class {
    webContents = new Contents()
    setBounds() {}
  },
  ImageView: class {
    image?: ReturnType<typeof picture>
    setImage(image: ReturnType<typeof picture>) { this.image = image }
    setBounds() {}
  },
  MessageChannelMain: class {
    port1 = new Port()
    port2 = new Port()
    constructor() {
      this.port1.other = this.port2
      this.port2.other = this.port1
    }
  },
  session: {
    fromPartition: (name: string) => Object.assign(new EventEmitter(), {
      setPermissionCheckHandler() {}, setPermissionRequestHandler() {}, setDevicePermissionHandler() {}, setDisplayMediaRequestHandler() {},
      webRequest: { onBeforeRequest() {} }, protocol: {
        handle(scheme: string, answer: (request: Request) => Promise<Response>) { routes.set(scheme + '://' + name + '/', answer) },
        unhandle(scheme: string) { routes.delete(scheme + '://' + name + '/') },
      },
      async clearStorageData() {},
    }),
  },
}))

const files = { folder: 'folder', cache: 'cache', script: '', preload: '' }
const built = {
  revision: 'aaaa1111', film: '0123456789abcdef.js', vendor: 'fedcba9876543210.js', assets: 'public', css: null,
  composition: { id: 'Film', width: 320, height: 180, fps: 30, duration: 120 }, scenes: null, sounds: null, inputs: [],
}

const flush = () => vi.advanceTimersByTimeAsync(0)
beforeEach(() => { vi.useFakeTimers() })
afterEach(() => {
  expect(vi.getTimerCount()).toBe(0)
  expect(pages.every((page) => page.destroyed)).toBe(true)
  pages.length = windows.length = captures.length = 0
  vi.useRealTimers()
})

function host() {
  type Child = { webContents?: Contents; image?: ReturnType<typeof picture> }
  const children: Child[] = []
  const visible: (string | undefined)[] = []
  const record = () => {
    const top = children.at(-1)
    visible.push(top?.image?.toJPEG().toString() ?? top?.webContents?.value)
  }
  const ports: Port[] = []
  const holder = Object.assign(new EventEmitter(), {
    getContentSize: () => [400, 300], isVisible: () => true, isDestroyed: () => false, isMinimized: () => false,
    webContents: {
      getZoomFactor: () => 1, isDestroyed: () => false,
      mainFrame: { postMessage: (_channel: string, _session: string, [port]: Port[]) => ports.push(port!) },
    },
    contentView: {
      children,
      addChildView(child: Child, index = children.length) {
        children.splice(index, 0, child)
        record()
      },
      removeChildView(child: Child) {
        if (children.includes(child)) children.splice(children.indexOf(child), 1)
        record()
      },
    },
  })
  return { holder, children, ports, visible }
}

it('keeps a still over a failed edit, recovers, retries one crash and releases the holder', async () => {
  const { holder, children } = host()
  const failed = vi.fn()
  const stage = new Stage('s', { visible: vi.fn(), failed, say: vi.fn(), drawn: vi.fn() })
  stage.place(holder as unknown as BrowserWindow, { session: 's', rect: { x: 0, y: 0, width: 320, height: 180 } })
  stage.show(files, built)
  await flush()
  const page = pages[0]!
  page.paint(page.requests[0]!)
  await flush()
  stage.show(files, { ...built, revision: 'bbbb2222' })
  await flush()
  page.port.postMessage({ kind: 'failed', id: page.requests[1]!.id, problem: { kind: 'run', at: null, text: 'Broken' } })
  await flush()
  expect(failed).toHaveBeenCalledOnce()
  expect(children).toHaveLength(2)
  expect(await stage.still()).toContain(Buffer.from(built.revision).toString('base64'))
  stage.show(files, { ...built, revision: 'cccc3333' })
  await flush()
  page.paint(page.requests[2]!)
  await flush()
  expect(children).toHaveLength(1)
  page.emit('render-process-gone')
  await flush()
  expect(pages).toHaveLength(2)
  pages[1]!.emit('render-process-gone')
  await flush()
  expect(pages).toHaveLength(2)
  expect(failed).toHaveBeenCalledTimes(2)
  stage.close()
  expect(children).toHaveLength(0)
  expect(holder.eventNames()).toEqual([])
})

it('keeps the confirmed frame through a page replacement and clamps it when a film shrinks', async () => {
  const { holder, children } = host()
  const failed = vi.fn()
  const stage = new Stage('s', { visible: vi.fn(), failed, say: vi.fn(), drawn: vi.fn() })
  stage.place(holder as unknown as BrowserWindow, { session: 's', rect: { x: 0, y: 0, width: 320, height: 180 } })
  for (let index = 0; index < 62; index++) {
    const revision = index.toString(16).padStart(8, '0')
    const composition = { ...built.composition, duration: index === 61 ? 40 : 120 }
    stage.show(files, { ...built, revision, composition })
    await flush()
    const page = pages.at(-1)!
    const request = page.requests.at(-1)!
    expect(request).toMatchObject({ kind: 'show', frame: index === 0 ? 0 : index === 61 ? 39 : 93, parts: { revision } })
    page.paint(request)
    await flush()
    if (index === 0) {
      const clock = { kind: 'clock', revision, frame: 93, sent: 1, rate: 1, playing: false, waiting: false, seq: 1 }
      page.ipc.emit('film-clock', { senderFrame: page.mainFrame }, clock)
      page.ipc.emit('film-clock', { senderFrame: {} }, { ...clock, frame: 8 })
      page.ipc.emit('film-clock', { senderFrame: page.mainFrame }, { ...clock, revision: 'deadbeef', frame: 7 })
    }
    expect(children).toHaveLength(1)
    expect(pages).toHaveLength(index < 60 ? 1 : 2)
  }
  expect(pages[0]!.destroyed).toBe(true)
  expect(failed).not.toHaveBeenCalled()
  stage.close()
})

it('waits for a starting page and never sends a replacement clock port without another request', async () => {
  const { holder, ports } = host()
  const win = holder as unknown as BrowserWindow
  const stage = new Stage('s', { visible: vi.fn(), failed: vi.fn(), say: vi.fn(), drawn: vi.fn() })
  stage.place(win, { session: 's', rect: { x: 0, y: 0, width: 320, height: 180 } })
  const first = stage.connect(win)
  await vi.advanceTimersByTimeAsync(3_900)
  stage.show(files, built)
  await flush()
  expect.soft(await first).toBe(true)
  expect(ports).toHaveLength(1)
  const closed = vi.fn()
  ports[0]!.on('close', closed)
  stage.sleep()
  expect.soft(closed).toHaveBeenCalledOnce()
  stage.show(files, built)
  await flush()
  expect.soft(ports).toHaveLength(1)
  expect(await stage.connect(win)).toBe(true)
  expect.soft(ports).toHaveLength(2)
  pages[1]!.emit('render-process-gone')
  await flush()
  expect.soft(ports).toHaveLength(2)
  stage.close()
})

it('expires a clock request at four seconds and never delivers that request later', async () => {
  const { holder, ports } = host()
  const win = holder as unknown as BrowserWindow
  const stage = new Stage('s', { visible: vi.fn(), failed: vi.fn(), say: vi.fn(), drawn: vi.fn() })
  const result = stage.connect(win)
  await vi.advanceTimersByTimeAsync(4_000)
  expect(await result).toBe(false)
  stage.place(win, { session: 's', rect: { x: 0, y: 0, width: 320, height: 180 } })
  stage.show(files, built)
  await flush()
  expect(ports).toHaveLength(0)
  stage.close()
})

it.each(['problem', 'failed'])('stops playback under the still after a %s, including on resize', async (kind) => {
  const { holder, children } = host()
  const stage = new Stage('s', { visible: vi.fn(), failed: vi.fn(), say: vi.fn(), drawn: vi.fn() })
  stage.place(holder as unknown as BrowserWindow, { session: 's', rect: { x: 0, y: 0, width: 320, height: 180 } })
  stage.show(files, built)
  await flush()
  const page = pages[0]!
  page.paint(page.requests[0]!)
  await flush()
  const problem = { kind: 'run', at: null, text: 'Broken' }
  if (kind === 'failed') {
    stage.show(files, { ...built, revision: 'bbbb2222' })
    await flush()
    page.port.postMessage({ kind, id: page.requests.at(-1)!.id, problem })
  } else page.port.postMessage({ kind, revision: built.revision, problem })
  await flush()
  holder.emit('resize')
  expect.soft(children).toHaveLength(2)
  expect.soft(page.messages).toContain('film-pause')
  expect.soft(page.muted).toBe(true)
  stage.show(files, { ...built, revision: 'cccc3333' })
  await flush()
  page.paint(page.requests.at(-1)!)
  await flush()
  expect(page.muted).toBe(false)
  expect(children).toHaveLength(1)
  stage.close()
})

it('a late problem from the previous revision cannot cancel the new draw', async () => {
  const { holder } = host()
  const drawn = vi.fn()
  const stage = new Stage('s', { visible: vi.fn(), failed: vi.fn(), say: vi.fn(), drawn })
  try {
    stage.place(holder as unknown as BrowserWindow, { session: 's', rect: { x: 0, y: 0, width: 320, height: 180 } })
    stage.show(files, built)
    await flush()
    const page = pages[0]!
    page.paint(page.requests[0]!)
    await flush()
    const next = { ...built, revision: 'bbbb2222' }
    stage.show(files, next)
    page.port.postMessage({ kind: 'problem', revision: built.revision, problem: { kind: 'run', at: null, text: 'Late' } })
    await flush()
    expect(page.requests.at(-1)?.parts.revision).toBe(next.revision)
    page.paint(page.requests.at(-1)!)
    await flush()
    expect(drawn).toHaveBeenLastCalledWith(next)
    expect(page.muted).toBe(false)
  } finally {
    stage.close()
  }
})

it('can restart a connected renderer even when its frame is already gone', async () => {
  const { holder, ports } = host()
  const win = holder as unknown as BrowserWindow
  const stage = new Stage('s', { visible: vi.fn(), failed: vi.fn(), say: vi.fn(), drawn: vi.fn() })
  try {
    stage.place(win, { session: 's', rect: { x: 0, y: 0, width: 320, height: 180 } })
    stage.show(files, built)
    await flush()
    expect(await stage.connect(win)).toBe(true)
    const page = pages[0]!
    page.send = () => { throw new Error('Frame disposed') }
    page.emit('render-process-gone')
    await flush()
    expect(ports).toHaveLength(1)
    expect(await stage.connect(win)).toBe(true)
    expect(ports).toHaveLength(2)
  } finally {
    stage.close()
  }
})

function edit(number: number) {
  const revision = number.toString(16).padStart(8, '0')
  return { ...built, revision, film: revision.repeat(2) + '.js' }
}

it('keeps the last picture and frame through edit 61 and reconnects only on request', async () => {
  const { holder, ports, visible, children } = host()
  const win = holder as unknown as BrowserWindow
  const stage = new Stage('s', { visible: vi.fn(), failed: vi.fn(), say: vi.fn(), drawn: vi.fn() })
  try {
    stage.place(win, { session: 's', rect: { x: 0, y: 0, width: 320, height: 180 } })
    for (let n = 1; n <= 60; n++) {
      stage.show(files, edit(n))
      await flush()
      const page = pages[0]!
      page.paint(page.requests.at(-1)!)
      await flush()
    }
    expect(pages).toHaveLength(1)
    expect(await stage.connect(win)).toBe(true)
    const closed = vi.fn()
    ports[0]!.once('close', closed)
    const first = pages[0]!
    first.ipc.emit('film-clock', { senderFrame: first.mainFrame }, {
      kind: 'clock', revision: edit(60).revision, frame: 93, sent: 1, rate: 1, playing: false, waiting: false, seq: 1,
    })
    visible.length = 0
    stage.show(files, edit(61))
    await flush()
    expect(pages).toHaveLength(2)
    expect(first.destroyed).toBe(true)
    expect(closed).toHaveBeenCalledOnce()
    expect(ports).toHaveLength(1)
    expect(await stage.connect(win)).toBe(true)
    expect(ports).toHaveLength(2)
    const next = pages[1]!
    const ask = next.requests[0]!
    expect(ask).toMatchObject({ frame: 93, parts: { revision: edit(61).revision } })
    next.paint(ask, edit(59).revision)
    await flush()
    expect(children).toHaveLength(2)
    expect(new Set(visible)).toEqual(new Set([edit(60).revision]))
    expect(await stage.still()).toContain(Buffer.from(edit(60).revision).toString('base64'))
    next.paint(ask)
    await flush()
    expect(children).toHaveLength(1)
    expect(visible.at(-1)).toBe(edit(61).revision)
  } finally {
    stage.close()
  }
})

it('connects to the replacement when the window asks while the old page is being captured', async () => {
  const { holder, ports } = host()
  const win = holder as unknown as BrowserWindow
  const stage = new Stage('s', { visible: vi.fn(), failed: vi.fn(), say: vi.fn(), drawn: vi.fn() })
  try {
    stage.place(win, { session: 's', rect: { x: 0, y: 0, width: 320, height: 180 } })
    stage.show(files, built)
    await flush()
    const first = pages[0]!
    first.paint(first.requests[0]!)
    await flush()
    stage.show(files, { ...edit(2), vendor: '1234567890abcdef.js' })
    const connected = stage.connect(win)
    await flush()
    expect(await connected).toBe(true)
    expect(ports).toHaveLength(1)
    const receive = vi.fn()
    pages[1]!.transport?.once('message', receive)
    ports[0]!.postMessage({ kind: 'play' })
    expect(receive).toHaveBeenCalledWith({ data: { kind: 'play' } })
  } finally {
    stage.close()
  }
})

it('going back to the build on screen stops a newer draw that is still holding the page', async () => {
  const { holder, visible } = host()
  const drawn = vi.fn()
  const stage = new Stage('s', { visible: vi.fn(), failed: vi.fn(), say: vi.fn(), drawn })
  try {
    stage.place(holder as unknown as BrowserWindow, { session: 's', rect: { x: 0, y: 0, width: 320, height: 180 } })
    stage.show(files, built)
    await flush()
    pages[0]!.paint(pages[0]!.requests[0]!)
    await flush()

    const preview = { ...built, revision: 'bbbb2222' }
    stage.show({ ...files, kept: () => null }, preview)
    stage.show(files, built)
    await flush()
    for (const page of pages) if (!page.destroyed && page.requests.length) page.paint(page.requests.at(-1)!)
    await flush()

    expect(drawn).toHaveBeenLastCalledWith(built)
    expect(visible).not.toContain(preview.revision)
  } finally {
    stage.close()
  }
})

it('releases a cancelled preview hold on the frame that was playing', async () => {
  const { holder } = host()
  const stage = new Stage('s', { visible: vi.fn(), failed: vi.fn(), say: vi.fn(), drawn: vi.fn() })
  try {
    stage.place(holder as unknown as BrowserWindow, { session: 's', rect: { x: 0, y: 0, width: 320, height: 180 } })
    stage.show(files, built)
    await flush()
    const page = pages[0]!
    page.paint(page.requests[0]!)
    await flush()
    page.hold = () => ({ frame: 23, playing: true })

    stage.show({ ...files, kept: () => null }, { ...built, revision: 'bbbb2222' })
    stage.show(files, built)
    await flush()

    const request = page.requests.at(-1)!
    expect(request).toMatchObject({ kind: 'show', parts: { revision: built.revision }, frame: 23, playing: true })
    page.paint(request)
    await flush()
  } finally {
    stage.close()
  }
})

it('does not hold or redraw a film that is already on screen', async () => {
  const { holder } = host()
  const stage = new Stage('s', { visible: vi.fn(), failed: vi.fn(), say: vi.fn(), drawn: vi.fn() })
  try {
    stage.place(holder as unknown as BrowserWindow, { session: 's', rect: { x: 0, y: 0, width: 320, height: 180 } })
    stage.show(files, built)
    await flush()
    const page = pages[0]!
    page.paint(page.requests[0]!)
    await flush()
    const hold = vi.fn(() => ({ frame: 0, playing: false }))
    page.hold = hold

    stage.show(files, built)
    await flush()

    expect(hold).not.toHaveBeenCalled()
    expect(page.requests).toHaveLength(1)
  } finally {
    stage.close()
  }
})

it('counts only revisions sent to the page when edits arrive before it is ready', async () => {
  const { holder } = host()
  const stage = new Stage('s', { visible: vi.fn(), failed: vi.fn(), say: vi.fn(), drawn: vi.fn() })
  try {
    stage.place(holder as unknown as BrowserWindow, { session: 's', rect: { x: 0, y: 0, width: 320, height: 180 } })
    for (let n = 1; n <= 61; n++) stage.show(files, edit(n))
    await flush()
    expect(pages).toHaveLength(1)
    expect(pages[0]!.requests.map((ask) => ask.parts.revision)).toEqual([edit(61).revision])
  } finally {
    stage.close()
  }
})

it('captures a paused revision once and refreshes the outgoing still after resizing', async () => {
  const { holder } = host()
  const stage = new Stage('s', { visible: vi.fn(), failed: vi.fn(), say: vi.fn(), drawn: vi.fn() })
  const place = (width: number) => stage.place(holder as unknown as BrowserWindow, {
    session: 's', rect: { x: 0, y: 0, width, height: 180 },
  })
  try {
    place(320)
    for (let n = 1; n <= 3; n++) {
      if (n === 3) place(300)
      stage.show(files, edit(n))
      await flush()
      const page = pages[0]!
      page.paint(page.requests.at(-1)!)
      await flush()
    }
    expect(captures).toEqual([edit(1).revision, edit(2).revision, edit(2).revision, edit(3).revision])
  } finally {
    stage.close()
  }
})

it('boots an unattached page without project files, binds it on first draw and disposes an unused page', async () => {
  const { holder, children } = host()
  const stage = new Stage('s', { visible: vi.fn(), failed: vi.fn(), say: vi.fn(), drawn: vi.fn() })
  const folder = await realpath(await mkdtemp(join(tmpdir(), 'video ')))
  const source = { ...files, folder, cache: folder, script: 'window.ready = true' }
  try {
    await writeFile(join(folder, built.film), 'export default 1')
    stage.warm(source)
    await flush()
    const page = pages[0]!
    const get = (path: string) => routes.get(page.url)!(new Request(page.url + path))
    expect(page.requests).toEqual([])
    expect(await (await get('page.js')).text()).toBe(source.script)
    expect(await (await get('')).text()).not.toContain('/parts/')
    expect((await get('parts/' + built.film)).status).toBe(404)
    stage.place(holder as unknown as BrowserWindow, { session: 's', rect: { x: 0, y: 0, width: 320, height: 180 } })
    expect(children).toHaveLength(0)
    stage.show(source, built)
    await flush()
    expect(pages).toHaveLength(1)
    expect(page.requests[0]).toMatchObject({ parts: { revision: built.revision } })
    expect(await (await get('parts/' + built.film)).text()).toBe('export default 1')
    stage.cancelWarm()
    expect(page.destroyed).toBe(false)
    stage.reset()
    stage.warm(source)
    await flush()
    stage.cancelWarm()
    expect(pages[1]!.destroyed).toBe(true)
    expect(routes.size).toBe(0)
  } finally {
    stage.close()
    await rm(folder, { recursive: true, force: true })
  }
})

it('rejects a draw outside the new duration even if the old frame was echoed', () => {
  const frame = built.composition.duration
  const ask = { kind: 'show' as const, parts: partsOf(built), id: 1, frame }
  const answer = { kind: 'drawn', revision: built.revision, id: 1, frames: [frame], width: 320, height: 180 }
  expect(reply(ask, answer)).toBeNull()
})
