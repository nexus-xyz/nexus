import { afterEach, expect, it, vi } from 'vitest'
import { FRESH } from '../reading'
import { Pane } from './host'
import type { Open, ToReader } from './protocol'

vi.mock('@/models/errors', () => ({ brokeDown: vi.fn() }))
vi.mock('@/models/notices', () => ({ notify: vi.fn() }))
vi.mock('@/services/platform', () => ({ platform: () => ({ os: 'mac' }), call: async () => new Uint8Array([1]) }))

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
    constructor() { ports.push(this.port1) }
  })
  const view = { link: vi.fn(), drawn: vi.fn(), fallback: vi.fn() }
  const pane = new Pane(host as unknown as HTMLElement, props, view)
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
afterEach(() => { vi.useRealTimers(); vi.unstubAllGlobals() })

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

it('leaves the keyboard where it is when the press was elsewhere', async () => {
  const { pane, park, host, ports } = setup()
  await park()
  host.dispatchEvent(new Event('focusout'))
  window.dispatchEvent(new Event('focus'))
  const at = (type: string) => host.dispatchEvent(Object.assign(new Event(type), { clientX: 120, clientY: 40, pointerId: 1, buttons: 1 }))
  at('pointermove')
  at('pointerup')
  ports[1]!.receive({ kind: 'drawn' })
  expect(ports[1]!.postMessage).toHaveBeenCalledWith({ kind: 'input', focus: false, events: [] })
  pane.close()
})

it('hands on a press that was here, with its release', async () => {
  const { pane, park, host, ports } = setup()
  await park()
  for (const type of ['pointerdown', 'pointerup']) host.dispatchEvent(Object.assign(new Event(type), { clientX: 120, clientY: 40, pointerId: 1, buttons: 1 }))
  ports[1]!.receive({ kind: 'drawn' })
  expect(ports[1]!.postMessage).toHaveBeenCalledWith({ kind: 'input', focus: true, events: [expect.objectContaining({ type: 'pointerdown' }), expect.objectContaining({ type: 'pointerup' })] })
  pane.close()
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
  expect(view.fallback).toHaveBeenCalledOnce()
  pane.close()
})
