import { afterEach, expect, it, vi } from 'vitest'
import { bounds } from './bounds'
import { crop, Draw, grid, partsOf } from './draw'
import { Queue } from './queue'

const built = {
  revision: '12345678', film: '0123456789abcdef.js', vendor: '0123456789abcdef.js', assets: 'public',
  composition: { id: 'Test', width: 1920, height: 1080, duration: 100, fps: 30 }, css: null, inputs: [], scenes: null, sounds: null,
}
const ask = { kind: 'sheet' as const, id: 4, parts: partsOf(built), frames: [15, 33], columns: 2, width: 320, numbers: true }
const drawn = { kind: 'drawn', id: 4, revision: built.revision, frames: [15, 33], width: 640, height: 180 }
afterEach(() => { vi.useRealTimers() })

it('accepts only the matching revision, request and ordered frames', async () => {
  const draw = new Draw()
  const result = draw.start(ask, new AbortController().signal)
  for (const wrong of [null, {}, { id: 3 }, { revision: 'aaaaaaaa' }, { frames: [33, 15] }, { frames: [15] }, { width: 0 }, { kind: 'failed' }]) {
    draw.hear(wrong && { ...drawn, ...wrong })
  }
  draw.hear(drawn)
  expect(await result).toEqual(drawn)
})

it('releases stale, timed out and cancelled draws without accepting late pictures', async () => {
  vi.useFakeTimers()
  const draw = new Draw()
  const stop = new AbortController()
  const first = draw.start(ask, stop.signal)
  const second = draw.start({ ...ask, id: 5 }, stop.signal)
  draw.hear(drawn)
  expect(await first).toBeNull()
  vi.advanceTimersByTime(5_000)
  expect(await second).toBeNull()
  const third = draw.start(ask, stop.signal)
  stop.abort()
  expect(await third).toBeNull()
  expect(vi.getTimerCount()).toBe(0)
})

it('bounds the capture surface, validates frames and crops inside the bitmap', () => {
  expect(grid(built, [0, 1, 2, 3, 4, 99], 480, true)?.size).toEqual({ width: 1440, height: 540 })
  for (const frames of [[], [100], [-1], [NaN], [0.5], Array(13).fill(0)]) expect(grid(built, frames, 480, true)).toBeNull()
  expect(grid(built, [0, 1, 2, 3], 4096, true)).toBeNull()
  expect(crop({ x: 0.95, y: 0.5, width: 0.2, height: 0.25 }, 100, 80)).toEqual({ x: 95, y: 40, width: 5, height: 20 })
  expect(crop({ x: 1, y: 0, width: 1, height: 1 }, 100, 80)).toBeNull()
})

it('scales CSS pixels, follows a resize on the right, and clips to the window', () => {
  const place = { session: 's', rect: { x: 100, y: 40, width: 200, height: 100 }, view: { width: 300, height: 200 } }
  expect(bounds(place, 1.5, [500, 330])).toEqual({ x: 200, y: 60, width: 300, height: 180 })
  expect(bounds({ ...place, fills: true }, 1.5, [500, 330])).toEqual({ x: 150, y: 60, width: 350, height: 180 })
  expect(bounds(place, 1, [150, 200])?.width).toBe(150)
  expect(bounds({ ...place, rect: null }, 1, [300, 200])).toBeNull()
  expect(bounds(place, NaN, [300, 200])).toBeNull()
})

it('serves looks in order before newer then older thumbnails, without overlap', async () => {
  const queue = new Queue()
  const owner = {}
  const order: string[] = []
  const add = (name: string, urgent = false) => queue.add(owner, urgent, async () => order.push(name))
  const jobs = [add('working'), add('old'), add('look', true), add('new'), add('look again', true)]
  expect(order).toEqual(['working'])
  await Promise.all(jobs)
  expect(order).toEqual(['working', 'look', 'look again', 'new', 'old'])
})

it('cancels one session without touching another and rejects work after close', async () => {
  const queue = new Queue()
  const owner = {}
  const active = queue.add(owner, true, (signal) => new Promise((done) => signal.addEventListener('abort', () => done('late'))))
  const pending = queue.add(owner, false, async () => 'late')
  const other = queue.add({}, false, async () => 'other')
  queue.cancel(owner)
  expect(await Promise.all([active, pending, other])).toEqual([null, null, 'other'])
  queue.close()
  expect(await queue.add({}, true, async () => 'late')).toBeNull()
})
