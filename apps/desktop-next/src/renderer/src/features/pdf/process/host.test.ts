import { afterEach, expect, it, vi } from 'vitest'
import { notify } from '@/models/notices'
import { FRESH } from '../reading'
import { Pane } from './host'
import type { Open, ToReader } from './protocol'

vi.mock('@/models/errors', () => ({ brokeDown: vi.fn() }))
vi.mock('@/models/notices', () => ({ notify: vi.fn() }))
const { invoke, identity, key } = vi.hoisted(() => {
  const key = '4-' + 'f'.repeat(32)
  return { invoke: vi.fn(async (_method: string, _params: unknown): Promise<unknown> => new Uint8Array([1])), identity: vi.fn(async () => ({ key })), key }
})
vi.mock('../read/alias', () => ({ cachedIdentity: identity }))
vi.mock('@/services/platform', () => ({ platform: () => ({ os: 'mac' }), call: invoke }))

class ElementFake extends EventTarget {
  sandbox = new Set()
  style = {}
  dataset = {}
  hidden = false
  isConnected = false
  tag: string
  attributes = new Map<string, string>()
  removed = false
  onload?: () => void
  constructor(tag: string) { super(); this.tag = tag }
  contentWindow = { postMessage: vi.fn() }
  getBoundingClientRect() { return { x: 100, y: 10, left: 100, top: 10, bottom: 410, right: 600, width: 500, height: 400 } }
  setAttribute(key: string, value: string) { this.attributes.set(key, value) }
  removeAttribute(key: string) { this.attributes.delete(key) }
  getContext() { return { transferFromImageBitmap() {} } }
  remove() { this.removed = true }
  focus() {}
}

class Port extends EventTarget {
  onmessage?: (event: { data: unknown }) => void
  receive(data: unknown) { this.onmessage?.({ data }) }
  postMessage = vi.fn((message: ToReader) => {
    if (message.kind === 'ping') this.receive({ kind: 'pong' })
    if (message.kind === 'confirm') this.receive({ kind: 'state', idle: true, active: false })
  })
  close() {}
}

const source = { bytes: new Uint8Array(4), sha256: 'abc', width: 4, size: 4, cut: false, block: vi.fn() }
const props = { source, file: '/a.pdf', path: 'a.pdf', forAgent: 'a.pdf' }
const panes = new Set<Pane>()
const channels = new Set<Port>()

function setup() {
  vi.useFakeTimers()
  const ports: Port[] = []
  const frames: ElementFake[] = []
  const pictures: ElementFake[] = []
  const host = Object.assign(new ElementFake('host'), {
    append(child: ElementFake) {
      if (child.tag === 'canvas') pictures.push(child)
      else { frames.push(child); child.onload?.() }
    },
  })
  class Observer { observe() {} disconnect() {} }
  vi.stubGlobal('ResizeObserver', Observer)
  vi.stubGlobal('MutationObserver', Observer)
  vi.stubGlobal('createImageBitmap', async () => ({ width: 500, height: 400 }))
  vi.stubGlobal('getComputedStyle', () => ({ backgroundColor: 'white', fontSize: '16px' }))
  vi.stubGlobal('window', new EventTarget())
  vi.stubGlobal('document', {
    documentElement: { dataset: {}, hasAttribute: () => false },
    createElement: (tag: string) => new ElementFake(tag),
    querySelector: () => null,
    elementFromPoint: () => frames.at(-1),
    get activeElement() { return frames.at(-1) },
  })
  vi.stubGlobal('MessageChannel', class {
    port1 = new Port()
    port2 = {}
    constructor() { ports.push(this.port1); channels.add(this.port1) }
  })
  const view = { link: vi.fn(), drawn: vi.fn(), failed: vi.fn() }
  const pane = new Pane(host as unknown as HTMLElement, props, view)
  panes.add(pane)
  const port = ports[0]!
  port.receive({ kind: 'drawn' })
  async function park() {
    pane.rest()
    port.receive({
      kind: 'picture', password: 'temporary', label: 'PDF, page 5 of 64',
      visit: { reading: FRESH, width: 500, top: 100, left: 7, typed: 'quasar', trail: { back: [], forward: [] }, past: [], future: [], outline: [], scans: [], texts: [], places: [] },
    })
    await vi.advanceTimersByTimeAsync(0)
    expect(pictures[0]?.attributes.get('aria-label')).toBe('PDF, page 5 of 64')
    expect(pictures[0]?.attributes.get('role')).toBe('document')
    expect(frames[0]?.removed).toBe(true)
  }
  return { pane, frames, host, ports, pictures, park, view }
}
afterEach(async () => {
  for (const pane of panes) pane.close()
  for (const port of channels) port.dispatchEvent(new Event('close'))
  panes.clear()
  channels.clear()
  await vi.advanceTimersByTimeAsync(0)
  vi.useRealTimers()
  vi.unstubAllGlobals()
  vi.clearAllMocks()
  invoke.mockReset()
  identity.mockReset()
})

const card = { id: 'oak', kind: { kind: 'spot', at: { page: 1, x: 32, y: 95 } }, hue: 'mint', card: { text: 'Oak', offset: [0, 0], size: [150, 96] }, created: 1, edited: 1 }
const drafts = { kind: 'drafts', notes: [card] }
function closing() {
  const { pane, ports, frames } = setup()
  frames[0]!.isConnected = true
  Object.assign(document, { body: { moveBefore: vi.fn() } })
  const port = ports[0]!
  return { pane, port, ports, frame: frames[0]! }
}

const read = { kind: 'call', method: 'app.pdf.notes', id: 7, params: { key } }
const empty = { notes: [], carried: false }
const oak = expect.objectContaining({ notes: [expect.objectContaining({ id: 'oak' })] })

async function closingWithDraft() {
  const first = closing()
  const disk = Promise.withResolvers<typeof empty>()
  invoke.mockReturnValueOnce(disk.promise)
  first.pane.close()
  first.port.receive(drafts)
  await vi.advanceTimersByTimeAsync(0)
  return disk
}

it('ignores a late read after a quick reopen and close without another edit', async () => {
  const disk = await closingWithDraft()
  const second = closing()
  const late = Promise.withResolvers<typeof empty>()
  invoke.mockReturnValueOnce(late.promise).mockResolvedValueOnce(true)
  second.port.receive(read)
  await vi.advanceTimersByTimeAsync(0)
  second.pane.close()
  late.resolve(empty)
  await vi.advanceTimersByTimeAsync(0)
  disk.resolve(empty)
  await vi.advanceTimersByTimeAsync(0)
  expect(invoke).toHaveBeenLastCalledWith('app.pdf.keepNotes', oak)
})

it('saves a handed draft if the reader dies before its first save', async () => {
  const disk = await closingWithDraft()
  const second = closing()
  invoke.mockResolvedValueOnce(empty).mockResolvedValueOnce(empty).mockResolvedValueOnce(true)
  second.port.receive(read)
  await vi.advanceTimersByTimeAsync(0)
  expect(second.port.postMessage).toHaveBeenCalledWith(expect.objectContaining({ value: oak }))
  second.port.dispatchEvent(new Event('close'))
  disk.resolve(empty)
  await vi.advanceTimersByTimeAsync(0)
  expect(invoke).toHaveBeenLastCalledWith('app.pdf.keepNotes', oak)
  expect(invoke.mock.calls.filter(([m]) => m === 'app.pdf.keepNotes')).toHaveLength(1)
  second.pane.close()
})

it('lets a replacement in the same pane claim drafts before the dead reader answers', async () => {
  const disk = await closingWithDraft()
  const { pane, ports } = setup()
  const late = Promise.withResolvers<typeof empty>()
  invoke.mockReturnValueOnce(late.promise).mockResolvedValueOnce(empty).mockResolvedValueOnce(true)
  ports[0]!.receive(read)
  await vi.advanceTimersByTimeAsync(0)
  ports[0]!.dispatchEvent(new Event('close'))
  late.resolve(empty)
  await vi.advanceTimersByTimeAsync(0)
  ports[1]!.receive(read)
  await vi.advanceTimersByTimeAsync(0)
  expect(ports[1]!.postMessage).toHaveBeenCalledWith(expect.objectContaining({ value: oak }))
  ports[1]!.receive({ ...read, method: 'app.pdf.keepNotes', params: { key, notes: [] } })
  await vi.advanceTimersByTimeAsync(0)
  pane.close()
  disk.resolve(empty)
  await vi.advanceTimersByTimeAsync(0)
  expect(invoke).toHaveBeenLastCalledWith('app.pdf.keepNotes', expect.objectContaining({ notes: [] }))
})

it('accepts drafts during the grace period after a reader error, even as its replacement starts', async () => {
  const { pane, port, frame } = closing()
  invoke.mockResolvedValueOnce(empty).mockResolvedValueOnce(true)
  port.receive({ kind: 'failed' })
  port.receive(drafts)
  await vi.advanceTimersByTimeAsync(0)
  expect(invoke).toHaveBeenLastCalledWith('app.pdf.keepNotes', oak)
  await vi.advanceTimersByTimeAsync(2_001)
  expect(frame.removed).toBe(true)
  pane.close()
})

it('hands a late draft to its replacement before the replacement can save', async () => {
  const { pane, port, ports } = closing()
  const disk = Promise.withResolvers<typeof empty>()
  port.receive({ kind: 'failed' })
  // The new frame can open, but its notes must include the old frame's last edit.
  const next = ports[1]!
  invoke.mockReturnValueOnce(disk.promise).mockResolvedValueOnce({ ...empty, damaged: true }).mockResolvedValueOnce(true)
  next.receive(read)
  await vi.advanceTimersByTimeAsync(0)
  expect(invoke).not.toHaveBeenCalled()
  port.receive(drafts)
  await vi.advanceTimersByTimeAsync(0)
  expect(next.postMessage).toHaveBeenCalledWith(expect.objectContaining({
    value: expect.objectContaining({ notes: [expect.objectContaining({ id: 'oak' })], carried: true, damaged: true }),
  }))
  next.receive({ ...read, method: 'app.pdf.keepNotes', params: { key, notes: [] } })
  await vi.advanceTimersByTimeAsync(0)
  disk.resolve(empty)
  await vi.advanceTimersByTimeAsync(0)
  expect(invoke.mock.calls.filter(([method]) => method === 'app.pdf.keepNotes')).toEqual([
    ['app.pdf.keepNotes', expect.objectContaining({ notes: [] })],
  ])
  pane.close()
})

it.each([true, false, 'notes-only'])('does not repeat a handed edit after the new save answered %s', async result => {
  const disk = await closingWithDraft()
  const second = closing()
  invoke.mockResolvedValueOnce(empty).mockResolvedValueOnce(result)
  second.port.receive(read)
  await vi.advanceTimersByTimeAsync(0)
  second.port.receive({ ...read, method: 'app.pdf.keepNotes', params: { key, notes: [] } })
  await vi.advanceTimersByTimeAsync(0)
  second.pane.close()
  disk.resolve(empty)
  await vi.advanceTimersByTimeAsync(3000)
  expect(invoke).toHaveBeenCalledTimes(3)
  expect(invoke).toHaveBeenLastCalledWith('app.pdf.keepNotes', expect.objectContaining({ notes: [] }))
})

it("waits for the closing port's final save before reading in the new frame", async () => {
  const { pane, port, ports } = closing()
  const saving = Promise.withResolvers<boolean>()
  const last = { ...empty, notes: [card] }
  invoke.mockReturnValueOnce(saving.promise).mockResolvedValueOnce(last)
  port.receive({ kind: 'failed' })
  ports[1]!.receive(read)
  port.receive({ ...read, method: 'app.pdf.keepNotes', params: { key, notes: [card] } })
  port.dispatchEvent(new Event('close'))
  await vi.advanceTimersByTimeAsync(0)
  expect(invoke).toHaveBeenCalledExactlyOnceWith('app.pdf.keepNotes', oak)
  saving.resolve(true)
  await vi.advanceTimersByTimeAsync(0)
  expect(ports[1]!.postMessage).toHaveBeenCalledWith(expect.objectContaining({ value: last }))
  pane.close()
})

it('finishes a carried draft when the reader dies with a rejected save in flight', async () => {
  const disk = await closingWithDraft()
  const { pane, port } = closing()
  const saving = Promise.withResolvers<boolean>()
  invoke.mockResolvedValueOnce(empty).mockReturnValueOnce(saving.promise).mockResolvedValueOnce(empty).mockResolvedValueOnce(true)
  port.receive(read)
  await vi.advanceTimersByTimeAsync(0)
  port.receive({ ...read, method: 'app.pdf.keepNotes', params: { key, notes: [card] } })
  port.dispatchEvent(new Event('close'))
  await vi.advanceTimersByTimeAsync(0)
  expect(invoke.mock.calls.filter(([method]) => method === 'app.pdf.keepNotes')).toHaveLength(1)
  saving.reject(new Error('Disconnected'))
  disk.resolve(empty)
  await vi.advanceTimersByTimeAsync(0)
  expect(invoke.mock.calls.filter(([method]) => method === 'app.pdf.keepNotes')).toHaveLength(2)
  expect(invoke).toHaveBeenLastCalledWith('app.pdf.keepNotes', oak)
  pane.close()
})

it('accepts a final save after the timer save was already on its way', async () => {
  const { pane, port } = closing()
  pane.close()
  for (const [id, text] of ['Oak', 'Oak tree'].entries()) {
    port.receive({ kind: 'call', id: id + 1, method: 'app.pdf.keepNotes', params: { key, notes: [{ ...card, card: { ...card.card, text } }] } })
  }
  await vi.advanceTimersByTimeAsync(0)
  expect(invoke).toHaveBeenCalledTimes(2)
  expect(invoke).toHaveBeenLastCalledWith('app.pdf.keepNotes', expect.objectContaining({
    notes: [expect.objectContaining({ card: expect.objectContaining({ text: 'Oak tree' }) })],
  }))
})

it('identifies the file again after a temporary failure when the frame closes', async () => {
  const { pane, port } = closing()
  pane.close()
  identity.mockRejectedValueOnce(new Error('Offline'))
  invoke.mockResolvedValueOnce({ notes: [], carried: false }).mockResolvedValueOnce(true)
  port.receive(drafts)
  await vi.advanceTimersByTimeAsync(3100)
  expect(invoke).toHaveBeenLastCalledWith('app.pdf.keepNotes', expect.objectContaining({ key, notes: [expect.objectContaining({ id: 'oak' })] }))
})

it('takes one bounded handoff only from the closing port and saves under the open file', async () => {
  const { pane, port } = closing()
  port.receive(drafts)
  await vi.advanceTimersByTimeAsync(0)
  expect(invoke).not.toHaveBeenCalled()
  pane.close()
  port.receive({ ...drafts, kind: 'notes' })
  port.receive({ ...drafts, key: 'another' })
  port.receive({ ...drafts, id: 'another' })
  port.receive({ ...drafts, notes: [] })
  port.receive({ ...drafts, file: '/wrong.pdf' })
  port.receive({ ...drafts, notes: Array(5001).fill(card) })
  port.receive({ ...drafts, notes: [null] })
  port.receive({ kind: 'call', method: 'app.pdf.notes', id: 1, params: { key } })
  await vi.advanceTimersByTimeAsync(0)
  expect(invoke).not.toHaveBeenCalled()
  invoke.mockResolvedValueOnce({ notes: [{ ...card, id: 'old' }], carried: false }).mockResolvedValueOnce(true)
  port.receive(drafts)
  port.receive({ ...drafts, notes: [{ ...card, id: 'duplicate' }] })
  await vi.advanceTimersByTimeAsync(0)
  expect(invoke).toHaveBeenCalledTimes(2)
  expect(invoke).toHaveBeenLastCalledWith('app.pdf.keepNotes', expect.objectContaining({
    key, file: '/a.pdf', notes: [expect.objectContaining({ id: 'old' }), expect.objectContaining({ id: 'oak' })],
  }))
})

it('saves the final reading position after a draft handoff', async () => {
  const { pane, port } = closing()
  pane.close()
  invoke.mockImplementation(async (method) => method === 'app.pdf.notes' ? empty : true)
  port.receive(drafts)
  port.receive({ kind: 'call', method: 'app.pdf.keepReading', id: 8, params: { reading: FRESH } })
  await vi.advanceTimersByTimeAsync(0)
  expect(invoke).toHaveBeenCalledWith('app.pdf.keepReading', { file: '/a.pdf', reading: FRESH })
  expect(invoke).toHaveBeenCalledWith('app.pdf.keepNotes', oak)
})

it('keeps a closing card through failed reads beyond the lifetime of its frame', async () => {
  const { pane, port, frame } = closing()
  pane.close()
  invoke.mockRejectedValueOnce(new Error()).mockRejectedValueOnce(new Error())
    .mockResolvedValueOnce({ notes: [], carried: false }).mockResolvedValueOnce(true)
  port.receive(drafts)
  await vi.advanceTimersByTimeAsync(2100)
  expect(frame.removed).toBe(true)
  expect(invoke.mock.calls.every(([method]) => method === 'app.pdf.notes')).toBe(true)
  await vi.advanceTimersByTimeAsync(2000)
  expect(invoke).toHaveBeenLastCalledWith('app.pdf.keepNotes', expect.objectContaining({ notes: [expect.objectContaining({ id: 'oak' })] }))
  expect(notify).toHaveBeenCalledTimes(1)
})

it('leaves early words for the next reader if the closing file changed', async () => {
  const { pane, port } = closing()
  pane.close()
  identity.mockRejectedValueOnce(Object.assign(new Error(), { kind: 'changed' }))
  port.receive(drafts)
  await vi.advanceTimersByTimeAsync(0)
  expect(invoke).not.toHaveBeenCalled()
  expect(notify).not.toHaveBeenCalled()
  const next = setup()
  invoke.mockResolvedValueOnce({ notes: [], carried: false })
  next.ports[0]!.receive({ kind: 'call', method: 'app.pdf.notes', id: 7, params: { key } })
  await vi.advanceTimersByTimeAsync(0)
  expect(next.ports[0]!.postMessage).toHaveBeenCalledWith(expect.objectContaining({
    kind: 'answer', id: 7, ok: true, value: { notes: [expect.objectContaining({ id: 'oak' })], carried: true },
  }))
  invoke.mockResolvedValueOnce(true)
  next.ports[0]!.receive({ ...read, method: 'app.pdf.keepNotes', params: { key, notes: [card] } })
  await vi.advanceTimersByTimeAsync(0)
  next.pane.close()
})


it('holds the labelled picture and password until the replacement draws', async () => {
  const { pane, park, host, ports, frames, pictures } = setup()
  await park()
  host.dispatchEvent(Object.assign(new Event('wheel'), { clientX: 120, clientY: 40, deltaY: 21, deltaX: 0 }))
  const open: Open = frames[1]!.contentWindow.postMessage.mock.calls[0]![0]
  expect(open.password).toBe('temporary')
  expect(open.visit).toMatchObject({ top: 100, left: 7, typed: 'quasar' })
  expect(pictures[0]?.removed).toBe(false)
  ports[1]!.receive({ kind: 'drawn' })
  expect(pictures[0]?.removed).toBe(true)
  expect(ports[1]!.postMessage).toHaveBeenCalledWith(expect.objectContaining({
    kind: 'input', events: [expect.objectContaining({ clientX: 20, clientY: 30, deltaY: 21 })],
  }))
  pane.close()
  expect(frames[1]?.removed).toBe(true)
})

it('wakes on approach inside the margin and ignores distant movement', async () => {
  const { pane, park, frames } = setup()
  await park()
  const move = (clientX: number) => window.dispatchEvent(Object.assign(new Event('pointermove'), { clientX, clientY: 50 }))
  move(10)
  expect(frames).toHaveLength(1)
  move(25)
  expect(frames).toHaveLength(2)
  pane.close()
})

it('wakes on window focus and only replays a fresh quote', async () => {
  const { pane, park, frames, ports } = setup()
  await park()
  window.dispatchEvent(new Event('focus'))
  expect(frames).toHaveLength(2)
  const quote = { page: 5, words: 'moon', sure: true }
  pane.update({ ...props, quote })
  pane.update({ ...props, quote })
  expect(ports[1]!.postMessage.mock.calls).toEqual([[{ kind: 'quote', quote }]])
  pane.close()
})

it('wakes on a followed answer and restores pane focus', async () => {
  const { pane, park, host, frames, ports } = setup()
  await park()
  const quote = { page: 3, words: 'orbit', sure: false }
  pane.update({ ...props, quote })
  expect(frames[1]?.contentWindow.postMessage.mock.calls[0]?.[0].quote).toEqual(quote)
  host.dispatchEvent(new Event('focusin'))
  ports[1]!.receive({ kind: 'drawn' })
  expect(ports[1]!.postMessage).toHaveBeenCalledWith({ kind: 'input', focus: true, events: [] })
  pane.close()
})

it('forgets a locked visit on close and rejects late frame requests', async () => {
  const { pane, park, ports, view } = setup()
  await park()
  pane.close()
  ports[0]!.receive({ kind: 'link', url: 'https://example.org' })
  expect(view.link).not.toHaveBeenCalled()
  const fresh = setup()
  expect(fresh.frames[0]!.contentWindow.postMessage.mock.calls[0]![0].password).toBeUndefined()
  fresh.pane.close()
})

it('wakes when the picture takes focus and delivers an unused shortcut once', async () => {
  const { pane, park, host, ports, frames } = setup()
  await park()
  host.dispatchEvent(new Event('focusin'))
  expect(frames).toHaveLength(2)
  const key = vi.fn()
  host.addEventListener('keydown', key)
  vi.stubGlobal('KeyboardEvent', class extends Event {
    constructor(type: string, init: KeyboardEventInit) { super(type); Object.assign(this, { key: init.key, metaKey: init.metaKey }) }
  })
  ports[1]!.receive({ kind: 'drawn' })
  ports[1]!.receive({ kind: 'key', event: {
    type: 'keydown', key: 'k', code: 'KeyK', metaKey: true, shiftKey: false, altKey: false, ctrlKey: false,
    clientX: 0, clientY: 0, button: 0, buttons: 0, deltaMode: 0, deltaX: 0, deltaY: 0, pointerId: 0,
  } })
  expect(key).toHaveBeenCalledOnce()
  expect(key.mock.calls[0]![0]).toMatchObject({ key: 'k', metaKey: true })
  pane.close()
})

it('tells the frame once that the pointer left it, and drops keys of a frame without the keyboard', () => {
  const { pane, host, ports } = setup()
  const port = ports[0]!
  const send = vi.spyOn(port, 'postMessage')
  window.dispatchEvent(new Event('pointermove'))
  expect(send).not.toHaveBeenCalledWith({ kind: 'left' })
  port.receive({ kind: 'state', idle: false, active: true })
  window.dispatchEvent(new Event('pointermove'))
  window.dispatchEvent(new Event('pointermove'))
  expect(send.mock.calls.filter(([message]) => (message as { kind: string }).kind === 'left')).toHaveLength(1)
  vi.stubGlobal('document', { ...document, activeElement: null })
  const key = vi.fn()
  host.addEventListener('keydown', key)
  port.receive({ kind: 'key', event: {
    type: 'keydown', key: 'w', code: 'KeyW', metaKey: true, shiftKey: false, altKey: false, ctrlKey: false,
    clientX: 0, clientY: 0, button: 0, buttons: 0, deltaMode: 0, deltaX: 0, deltaY: 0, pointerId: 0,
  } })
  expect(key).not.toHaveBeenCalled()
  pane.close()
})

it('opens again as soon as the process of the frame ends', () => {
  const { pane, ports, frames } = setup()
  ports[0]!.dispatchEvent(new Event('close'))
  expect(frames).toHaveLength(2)
  // The port of the frame that is gone says nothing more.
  ports[0]!.dispatchEvent(new Event('close'))
  expect(frames).toHaveLength(2)
  pane.close()
})

it('keeps the still during a failed wake and retries the frame once', async () => {
  const { pane, park, ports, pictures, frames, view } = setup()
  await park()
  window.dispatchEvent(new Event('focus'))
  ports[1]!.receive({ kind: 'failed' })
  expect(frames).toHaveLength(3)
  expect(pictures[0]?.removed).toBe(false)
  ports[2]!.receive({ kind: 'failed' })
  expect(view.failed).toHaveBeenCalledOnce()
  pane.close()
})

it('does not restore a deleted saved note when an older pane hands off a different draft', async () => {
  const old = closing()
  const next = closing()
  const draft = { ...card, id: 'birch', card: { ...card.card, text: 'Birch' } }
  const oldRead = Promise.withResolvers<{ notes: (typeof card)[]; carried: boolean }>()
  const saving = Promise.withResolvers<boolean>()
  const initial = { notes: [card], carried: false }
  invoke.mockResolvedValueOnce(initial).mockReturnValueOnce(oldRead.promise)
    .mockReturnValueOnce(saving.promise).mockResolvedValueOnce(empty).mockResolvedValueOnce(true)
  next.port.receive(read)
  await vi.advanceTimersByTimeAsync(0)

  old.pane.close()
  old.port.receive({ kind: 'drafts', notes: [draft] })
  await vi.advanceTimersByTimeAsync(0)
  next.port.receive({ ...read, method: 'app.pdf.keepNotes', params: { key, notes: [] } })
  await vi.advanceTimersByTimeAsync(0)
  expect(invoke).toHaveBeenLastCalledWith('app.pdf.keepNotes', expect.objectContaining({ notes: [] }))

  oldRead.resolve(initial)
  await vi.advanceTimersByTimeAsync(0)
  expect(invoke).toHaveBeenLastCalledWith('app.pdf.keepNotes', expect.objectContaining({ notes: [] }))
  saving.resolve(true)
  await vi.advanceTimersByTimeAsync(0)
  const saved = invoke.mock.calls.at(-1)?.[1] as { notes?: Array<{ id: string }> }
  expect(saved.notes?.map(note => note.id)).toEqual(['birch'])
})

it.each(['edited', 'deleted'] as const)('keeps a carried note %s if the first save rejects as the frame dies', async action => {
  const disk = await closingWithDraft()
  const next = closing()
  const saving = Promise.withResolvers<boolean>()
  const edited = { ...card, edited: 2, card: { ...card.card, text: 'Oak revised' } }
  invoke.mockResolvedValueOnce(empty).mockReturnValueOnce(saving.promise)
    .mockResolvedValueOnce({ notes: [card], carried: false }).mockResolvedValueOnce(true)
  next.port.receive(read)
  await vi.advanceTimersByTimeAsync(0)
  expect(next.port.postMessage).toHaveBeenCalledWith(expect.objectContaining({ value: oak }))

  next.port.receive({ ...read, method: 'app.pdf.keepNotes', params: { key, notes: action === 'edited' ? [edited] : [] } })
  await vi.advanceTimersByTimeAsync(0)
  next.port.dispatchEvent(new Event('close'))
  saving.reject(new Error('Disconnected'))
  disk.resolve(empty)
  await vi.advanceTimersByTimeAsync(0)

  expect(invoke).toHaveBeenLastCalledWith('app.pdf.keepNotes', expect.objectContaining({
    notes: action === 'edited' ? [expect.objectContaining({
      id: 'oak', edited: 2, card: expect.objectContaining({ text: 'Oak revised' }),
    })] : [],
  }))
})

// A disk that is real in one respect: one job at a time, in order, by key.
type N = typeof card
const text = (id: string, words = id, edited = 1): N => ({ ...card, id, edited, card: { ...card.card, text: words } })
function disk(start: N[]) {
  const kept = new Map<string, N[]>([[key, start]])
  const badReads = new Set<number>()
  let reads = 0
  let turn = Promise.resolve() as Promise<unknown>
  invoke.mockImplementation((method: string, params: unknown) => {
    const { key: k, notes } = params as { key: string; notes: N[] }
    if (method !== 'app.pdf.notes' && method !== 'app.pdf.keepNotes') return Promise.resolve(undefined)
    const save = method === 'app.pdf.keepNotes'
    const r = save ? 0 : ++reads
    const job = turn.then(() => new Promise(done => setTimeout(done, 10))).then(() => {
      if (badReads.has(r)) throw new Error('read failed')
      if (!save) return { notes: kept.get(k) ?? [], carried: false }
      kept.set(k, notes)
      return true
    })
    turn = job.catch(() => {})
    return job
  })
  return { ids: () => kept.get(key)!.map(one => one.id), badReads }
}
const keep = (notes: N[]) => ({ ...read, id: 9, method: 'app.pdf.keepNotes', params: { key, notes } })
const wait = (ms: number) => vi.advanceTimersByTimeAsync(ms)


it.each([{ badRead: 0, pause: 0 }, { badRead: 3, pause: 500 }])(
  'keeps a carried note deleted when a second old pane hands off, %o', async ({ badRead, pause }) => {
    const one = closing(), two = closing(), next = closing()
    const d = disk([])
    one.pane.close(); one.port.receive({ kind: 'drafts', notes: [text('oak')] })
    await wait(1)
    next.port.receive(read); await wait(25)
    expect(next.port.postMessage).toHaveBeenCalledWith(expect.objectContaining({ value: oak }))
    if (badRead) d.badReads.add(badRead)
    two.pane.close(); two.port.receive({ kind: 'drafts', notes: [text('birch')] })
    await wait(pause || 1)
    next.port.receive(keep([])); await wait(3000)
    expect(d.ids()).toEqual(['birch'])
  })
