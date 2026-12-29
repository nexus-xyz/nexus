import { act, createElement, Profiler } from 'react'
import { createRoot } from 'react-dom/client'
import { afterEach, expect, test, vi } from 'vitest'
import { startNote, useWritingNote } from '@/models/film/notesWrite'
import { Playback } from '@/models/film/playback'
import * as store from '@/models/film/store'
import * as live from '@/models/sessions/live'
import { setPlatform } from '@/services/platform'
import { sampleFilm } from '@/services/platform/filmSample'
import * as ui from '@/ui'
import { Timeline } from './Timeline'
import { Status, Toolbar } from './Toolbar'
import { Readout } from './Transport'
import { Video } from './Video'
import { NoteAt } from './noteBox'
import * as notes from './notes'

afterEach(() => vi.unstubAllGlobals())

// React owns the tree. These host nodes only count measurements and record writes.
function host() {
  const measure = vi.fn(() => 640)
  const nodes: Node[] = []
  class Node extends EventTarget {
    nodeType = 1
    ownerDocument = document
    style = { transform: '', setProperty() {} }
    attributes = new Map<string, string>()
    constructor(readonly tagName: string) {
      super()
      nodes.push(this)
    }
    get nodeName() { return this.tagName }
    get clientWidth() { return measure() }
    getBoundingClientRect = measure
    parentElement?: Node
    text?: { data: string }
    replaceChildren(text: { data: string }) { this.text = text }
    appendChild(child: Node) { child.parentElement = this }
    removeChild() {}
    insertBefore() {}
    setAttribute(key: string, value: string) { this.attributes.set(key, value) }
    removeAttribute(key: string) { this.attributes.delete(key) }
  }
  const page = Object.assign(new EventTarget(), {
    nodeType: 9,
    createElement: (name: string) => new Node(name.toUpperCase()),
    createElementNS: (_: string, name: string) => new Node(name),
    createTextNode: (data: string) => ({ nodeType: 3, data }),
  })
  const window = { document: page, HTMLIFrameElement: class {} }
  vi.stubGlobal('document', Object.assign(page, { defaultView: window }))
  vi.stubGlobal('window', window)
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  vi.stubGlobal('ResizeObserver', class {
    constructor(private change: (entries: unknown[]) => void) {}
    observe() { this.change([{ contentRect: { width: 640 }, borderBoxSize: [{ inlineSize: 640 }] }]) }
    disconnect() {}
  })
  return { nodes, measure, root: createRoot(document.createElement('div')) }
}

test('a dense timeline plays through 60 frames and clock corrections without a React commit or layout read', async () => {
  const film = sampleFilm('test', 'dense')
  if (!store.isOpen(film)) throw new Error('Expected an open film')
  const { nodes, measure, root } = host()
  const commits = vi.fn()
  const photos = Promise.withResolvers<{ frame: number; url: string }[]>()
  const capture = vi.fn(async (): Promise<{ frame: number; url: string }[]> => []).mockImplementationOnce(() => photos.promise)
  setPlatform({ call: capture } as never)
  let tick: FrameRequestCallback
  vi.stubGlobal('requestAnimationFrame', (fn: FrameRequestCallback) => {
    tick = fn
    return 1
  })
  vi.stubGlobal('cancelAnimationFrame', vi.fn())
  let now = 1000
  const date = vi.spyOn(Date, 'now').mockImplementation(() => now)
  const playback = new Playback(film.revision, film.open)
  const port = Object.assign(new EventTarget(), { onmessage: null, close() {}, postMessage() {} }) as unknown as MessagePort
  const stop = playback.connect(film.revision, film.open, async () => port, { key() {}, picked() {} })
  const send = (frame: number, playing: boolean, seq = 0) => port.onmessage!(new MessageEvent('message', {
    data: { kind: 'clock', revision: film.revision, frame, playing, waiting: false, sent: now, seq, rate: 1 },
  }))
  try {
    await act(async () => {
      root.render(createElement(Profiler, { id: 'timeline', onRender: commits }, createElement(Timeline, { film, playback, ref: null, notes: [] }),
        createElement('div', null, createElement(Readout, { film: film.open, playback }))))
    })
    act(() => send(0, false))
    const head = nodes.find((node) => node.attributes.has('data-playhead'))!
    const timer = nodes.find((node) => node.attributes.get('role') === 'timer')!
    const ruler = nodes.find((node) => node.attributes.get('role') === 'slider')!
    expect(timer.text?.data).toBe('0:00.0 / 5:00.0')
    const initial = head.style.transform
    expect(measure).toHaveBeenCalled()
    expect(commits).toHaveBeenCalled()
    measure.mockClear()
    commits.mockClear()
    act(() => send(0, true))
    await act(async () => photos.resolve([{ frame: 0, url: 'picture' }]))
    expect(nodes.some((node) => node.tagName === 'IMG' && node.attributes.get('src') === 'picture')).toBe(true)
    for (let frame = 1; frame <= 60; frame++) {
      now = 1000 + Math.ceil(frame * 1000 / film.open.fps)
      act(() => {
        tick(now)
        if (!(frame % 15)) send(frame, true)
      })
    }
    expect(head.style.transform).not.toBe(initial)
    expect(measure).not.toHaveBeenCalled()
    expect(commits).not.toHaveBeenCalled()
    expect(timer.text?.data).toBe('0:02.0 / 5:00.0')
    expect(ruler.attributes.get('aria-valuenow')).toBe('0')
    act(() => send(60, false))
    expect(ruler.attributes.get('aria-valuenow')).toBe('60')
    act(() => {
      playback.seek(120)
      send(120, true, 1)
    })
    expect(ruler.attributes.get('aria-valuetext')).toBe('0:04.0 of 5:00.0')
  } finally {
    act(() => root.unmount())
    date.mockRestore()
    stop()
  }
})

test('the popover passes the close callback and closes when its session finishes writing', async () => {
  const { root } = host()
  const target = { revision: 'abcd1234', composition: 'Title', from: 0, to: null, area: null, element: null }
  const onClose = vi.fn()
  const session = 'draft'
  const box = vi.spyOn(notes, 'NoteBox').mockReturnValue(null)
  vi.spyOn(ui, 'PopoverContent').mockImplementation(({ children }) => createElement('div', null, children))
  try {
    startNote(session, target)
    await act(async () => root.render(createElement(NoteAt, { session, target, root: { current: null }, onClose })))
    expect(box.mock.calls[0]![0]).toEqual({ session, onClose })
    expect(onClose).not.toHaveBeenCalled()
    act(() => useWritingNote.setState({ draft: undefined }))
    expect(onClose).toHaveBeenCalledOnce()
  } finally {
    act(() => root.unmount())
    vi.restoreAllMocks()
  }
})

test('choosing the open film leaves live playback alone and returns a preview to current', async () => {
  const { root } = host()
  const call = vi.fn(async () => {})
  setPlatform({ call } as never)
  vi.stubGlobal('requestAnimationFrame', vi.fn())
  vi.spyOn(ui, 'MenuContent').mockImplementation(({ children }) => createElement('div', null, children))
  const item = vi.spyOn(ui, 'MenuCheckItem').mockReturnValue(createElement('div'))
  const choose = async (shot: string, index: number) => {
    item.mockClear()
    await act(async () => root.render(createElement(Toolbar, { state: sampleFilm('s', shot) })))
    item.mock.calls[index]![0].onSelect!()
  }
  try {
    await choose('paused', 0)
    expect(call).not.toHaveBeenCalled()
    await choose('version', 0)
    expect(call).toHaveBeenCalledExactlyOnceWith('app.film.showVersion', { session: 's', version: null })
    await choose('paused', 1)
    expect(call).toHaveBeenLastCalledWith('app.film.choose', { session: 's', composition: sampleFilm('s', 'paused').compositions[1]!.id })
  } finally {
    act(() => root.unmount())
    vi.restoreAllMocks()
  }
})

test('mounted Video keeps each new live turn once with no note composer', async () => {
  const { root } = host()
  const call = vi.fn(async () => {})
  setPlatform({ call } as never)
  vi.spyOn(store, 'useFilm').mockReturnValue(undefined)
  let current: live.LiveSession
  vi.spyOn(live, 'useLive').mockImplementation((_, select) => select(current))
  const update = async (key?: string, kept = false) => {
    current = { kept, loaded: !!key, ended: key, settled: key ? [{ kind: 'end', key, status: 'completed' }] : [] } as unknown as live.LiveSession
    await act(async () => root.render(createElement(Video, { session: 's' })))
  }
  try {
    await update()
    await update('saved', true)
    await update('old')
    expect(call).not.toHaveBeenCalled()
    await update('new')
    await update('new')
    expect(call).toHaveBeenCalledExactlyOnceWith('app.film.keepVersion', { session: 's' })
  } finally {
    act(() => root.unmount())
    vi.restoreAllMocks()
  }
})

test('a notice can be dismissed and a different one appears', async () => {
  const { root } = host()
  const button = vi.fn((_props: React.ComponentProps<typeof ui.IconButton>) => null)
  vi.spyOn(ui as { IconButton: unknown }, 'IconButton', 'get').mockReturnValue(button)
  const state = sampleFilm('s', 'notice')
  const render = async (notice = state.notice) => {
    button.mockClear()
    await act(async () => root.render(createElement(Status, { state: { ...state, notice } })))
    return button.mock.calls.find(([props]) => props.label === 'Dismiss notice')?.[0]
  }
  try {
    const dismiss = await render()
    expect(dismiss).toBeDefined()
    act(() => dismiss!.onClick!({} as never))
    expect(await render()).toBeUndefined()
    expect(await render('Another file changed.')).toBeDefined()
  } finally {
    act(() => root.unmount())
    vi.restoreAllMocks()
  }
})
