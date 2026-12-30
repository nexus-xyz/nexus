import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import type { BookState } from '../book'
import type { NotebookState } from '../notebook'
import { Held, HOLD_MS, replay } from './input'
import { Lifecycle, PARK_IDLE_MS } from './lifecycle'
import type { Input } from './protocol'
import { canRest } from './visit'

beforeEach(() => { vi.useFakeTimers() })
afterEach(() => { vi.useRealTimers(); vi.unstubAllGlobals() })

function frame(drawn = true) {
  const actions = { open: vi.fn(), end: vi.fn(), ping: vi.fn(), rest: vi.fn(), failed: vi.fn() }
  const pane = new Lifecycle(actions)
  actions.ping.mockImplementation(() => pane.pong())
  pane.wake()
  if (drawn) pane.drawn()
  return { actions, pane }
}

it('waits for quiet, saves, shows the picture and only then ends the frame', async () => {
  const { pane, actions } = frame()
  vi.advanceTimersByTime(PARK_IDLE_MS - 1)
  pane.activity()
  vi.advanceTimersByTime(PARK_IDLE_MS - 1)
  expect(actions.rest).not.toHaveBeenCalled()
  vi.advanceTimersByTime(1)
  const show = vi.fn()
  await pane.picture(async () => show)
  expect(actions.rest).toHaveBeenCalledBefore(show)
  expect(show).toHaveBeenCalledBefore(actions.end)
  pane.wake()
  pane.wake()
  expect(actions.open).toHaveBeenCalledTimes(2)
})

it('cancels a pending capture when the person resumes work', async () => {
  const { pane, actions } = frame()
  vi.advanceTimersByTime(PARK_IDLE_MS)
  const show = vi.fn()
  const capture = pane.picture(async () => show)
  pane.activity()
  await capture
  expect(show).not.toHaveBeenCalled()
  expect(actions.end).not.toHaveBeenCalled()
})

it('keeps selections, find, scans, forms, edits, ink, tools and pending saves live', () => {
  const book = { pages: 3 } as BookState
  const notes = { ready: true, saved: true } as NotebookState
  expect(canRest(book, notes, false)).toBe(true)
  for (const key of ['selection', 'choosing', 'finding', 'scanning', 'xfaDrawn', 'flash', 'failed']) {
    expect(canRest({ ...book, [key]: true }, notes, false)).toBe(false)
  }
  for (const key of ['tool', 'editing', 'selected', 'stroke', 'ready', 'saved']) {
    expect(canRest(book, { ...notes, [key]: !['saved', 'ready'].includes(key) }, false)).toBe(false)
  }
  expect(canRest(book, notes, true)).toBe(false)
})

it('reopens a dead frame once and reports the second failure', () => {
  const { pane, actions } = frame()
  actions.ping.mockReset()
  vi.advanceTimersByTime(10_000)
  expect(actions.open).toHaveBeenCalledOnce()
  vi.advanceTimersByTime(5_000)
  expect(actions.open).toHaveBeenCalledTimes(2)
  pane.died()
  expect(actions.failed).toHaveBeenCalledOnce()
  expect(actions.open).toHaveBeenCalledTimes(2)
})

it('opens again each time when it lasted for a while in between', () => {
  const { pane, actions } = frame()
  for (let n = 2; n < 5; n++) {
    vi.setSystemTime(Date.now() + 61_000)
    pane.died()
    expect(actions.open).toHaveBeenCalledTimes(n)
    pane.drawn()
  }
  expect(actions.failed).not.toHaveBeenCalled()
  pane.close()
})

it('waits for a slow first draw while the frame answers', () => {
  const { pane, actions } = frame(false)
  vi.advanceTimersByTime(9_999)
  expect(actions.ping).not.toHaveBeenCalled()
  vi.advanceTimersByTime(1)
  expect(actions.ping).toHaveBeenCalledOnce()
  vi.advanceTimersByTime(60_000)
  expect(actions.open).toHaveBeenCalledOnce()
  expect(actions.failed).not.toHaveBeenCalled()
  pane.drawn()
  expect(pane.phase).toBe('live')
  pane.close()
  actions.ping.mockClear()
  vi.advanceTimersByTime(PARK_IDLE_MS)
  expect(actions.ping).not.toHaveBeenCalled()
  expect(actions.rest).not.toHaveBeenCalled()
})

it('ends an opening frame after two missed pings, then reports a second failure', () => {
  const { pane, actions } = frame(false)
  actions.ping.mockReset()
  vi.advanceTimersByTime(10_000)
  expect(actions.ping).toHaveBeenCalledOnce()
  vi.advanceTimersByTime(5_000)
  expect(actions.ping).toHaveBeenCalledTimes(2)
  expect(actions.open).toHaveBeenCalledOnce()
  vi.advanceTimersByTime(5_000)
  expect(actions.end).toHaveBeenCalledOnce()
  expect(actions.open).toHaveBeenCalledTimes(2)
  vi.advanceTimersByTime(20_000)
  expect(actions.failed).toHaveBeenCalledOnce()
  expect(actions.open).toHaveBeenCalledTimes(2)
  expect(pane.phase).toBe('closed')
})

it('retries again if a responsive but undrawn frame dies outside the retry window', () => {
  const { pane, actions } = frame(false)
  pane.died()
  vi.advanceTimersByTime(60_001)
  pane.died()
  expect(actions.open).toHaveBeenCalledTimes(3)
  expect(actions.failed).not.toHaveBeenCalled()
  pane.close()
})

it('adds adjacent wheels, preserves key order and discards expired input', () => {
  const held = new Held()
  const wheel = { type: 'wheel', deltaX: 0, deltaY: 2 } as Input
  held.add({ ...wheel })
  held.add({ ...wheel })
  held.add({ type: 'keydown', key: 'PageDown' } as Input)
  held.add({ ...wheel })
  expect(held.drain().map(e => e.key || e.deltaY)).toEqual([4, 'PageDown', 2])
  held.add(wheel)
  vi.advanceTimersByTime(HOLD_MS + 1)
  expect(held.drain()).toEqual([])
})

it('scrolls for a replayed page key but respects a handled arrow', () => {
  vi.stubGlobal('KeyboardEvent', class { constructor(public type: string, public init: Input) {} })
  vi.stubGlobal('document', { elementFromPoint: () => null })
  const scrollBy = vi.fn()
  const pages = { scrollBy, clientHeight: 500, dispatchEvent: vi.fn().mockReturnValueOnce(true).mockReturnValueOnce(false) }
  replay(pages as unknown as HTMLElement, ['PageDown', 'ArrowLeft'].map(key => ({ type: 'keydown', key }) as Input))
  expect(scrollBy.mock.calls).toEqual([[0, 500]])
})

it('replays a completed press at its original point with modifiers', () => {
  const target = Object.assign(new EventTarget(), { closest: () => null })
  const hit = vi.fn(() => target)
  vi.stubGlobal('document', { elementFromPoint: hit, getSelection: () => null })
  vi.stubGlobal('HTMLElement', class {})
  class Mouse extends Event {
    constructor(type: string, init: MouseEventInit) {
      super(type, init)
      Object.assign(this, { clientX: init.clientX, clientY: init.clientY, shiftKey: init.shiftKey })
    }
  }
  vi.stubGlobal('PointerEvent', Mouse)
  vi.stubGlobal('MouseEvent', Mouse)
  const events: Event[] = []
  for (const kind of ['pointerdown', 'pointerup', 'click']) target.addEventListener(kind, e => events.push(e))
  const press = { button: 0, clientX: 28, clientY: 89, shiftKey: true } as Input
  replay({} as HTMLElement, [{ ...press, type: 'pointerdown' }, { ...press, type: 'pointerup' }])
  expect(hit).toHaveBeenCalledWith(28, 89)
  expect(events.map(e => e.type)).toEqual(['pointerdown', 'pointerup', 'click'])
  expect(events[2]).toMatchObject({ shiftKey: true, clientX: 28, clientY: 89 })
})

it('bounds a burst of keys and makes space when it expires', () => {
  const held = new Held()
  const key = (n: number) => ({ type: 'keydown', key: String(n) }) as Input
  for (let i = 0; i < 80; i++) held.add(key(i))
  expect(held.drain()).toEqual(Array.from({ length: 64 }, (_, i) => key(i)))
  for (let i = 0; i < 64; i++) held.add(key(i))
  vi.advanceTimersByTime(2001)
  held.add(key(99))
  expect(held.drain()).toEqual([key(99)])
})
